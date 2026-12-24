//! Rust implementation of the QQ/WeChat protocols described by
//! https://github.com/l1n6yun/DeltaForceAPI (eaeae93208b78098650fca00afacb9c528c4dd1a).
//! Credentials never leave the server except in requests to Tencent's fixed endpoints.
use crate::{ApiError, api_error, wegame};
use axum::{Json, http::StatusCode};
use base64::{Engine, engine::general_purpose::STANDARD};
use regex::Regex;
use reqwest::{
    Client, Url,
    cookie::{CookieStore, Jar},
};
use serde_json::{Value, json};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
pub struct Attempt {
    id: String,

    client: Client,
    jar: Arc<Jar>,
    qr_sig: String,
    login_sig: String,

    created: Instant,
    last_poll: Option<Instant>,
}
fn upstream(error: impl std::fmt::Display) -> ApiError {
    eprintln!("腾讯处理错误类型：{}", std::any::type_name_of_val(&error));
    // Do not echo request URLs or upstream payloads: they may contain OAuth credentials.
    api_error(
        StatusCode::BAD_GATEWAY,
        "腾讯接口请求失败，请重试；若登录过期，请重新扫码",
    )
}
fn network_error(stage: &str, error: reqwest::Error) -> ApiError {
    let endpoint = error
        .url()
        .map(|u| format!("{}{}", u.host_str().unwrap_or(""), u.path()))
        .unwrap_or_default();
    let reason = if error.is_timeout() {
        "请求超时".to_owned()
    } else if let Some(status) = error.status() {
        format!("HTTP {}", status.as_u16())
    } else if error.is_connect() {
        "连接失败".to_owned()
    } else if error.is_decode() {
        "响应格式异常".to_owned()
    } else {
        "网络传输失败".to_owned()
    };
    // Host/path and error category only. Never log query strings, tokens or Cookies.
    eprintln!("腾讯登录步骤 [{stage}] {endpoint}：{reason}");
    (
        StatusCode::BAD_GATEWAY,
        Json(
            json!({"error":format!("{stage}失败：{reason}"),"stage":stage,
        "retryable": error.is_timeout() && stage == "查询 QQ 扫码状态"}),
        ),
    )
}
async fn send(
    request: reqwest::RequestBuilder,
    stage: &str,
) -> Result<crate::request_log::LoggedResponse, ApiError> {
    crate::request_log::send(request)
        .await
        .map_err(|e| network_error(stage, e))?
        .error_for_status()
        .map_err(|e| network_error(stage, e))
}
fn protocol(message: &str) -> ApiError {
    api_error(StatusCode::BAD_GATEWAY, message)
}
fn hash(seed: u32, text: &str) -> u32 {
    text.bytes()
        .fold(seed, |n, b| n.wrapping_mul(33).wrapping_add(u32::from(b)))
        & 0x7fffffff
}
fn random_id() -> Result<String, ApiError> {
    let mut bytes = [0; 24];
    getrandom::fill(&mut bytes).map_err(upstream)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
fn jar_value(jar: &Jar, url: &str, name: &str) -> Option<String> {
    let url = Url::parse(url).ok()?;
    let cookies = jar.cookies(&url)?;
    cookies.to_str().ok()?.split(';').find_map(|part| {
        let (key, val) = part.trim().split_once('=')?;
        (key == name).then(|| val.to_owned())
    })
}
fn integer(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_str()?.parse().ok())
}
fn callback_args(text: &str) -> Result<Vec<String>, ApiError> {
    let call = Regex::new(r"(?s)\A\s*ptuiCB\s*\((.*)\)\s*;?\s*\z").unwrap();
    let captures = call
        .captures(text.trim_start_matches('\u{feff}'))
        .ok_or_else(|| protocol("QQ 扫码状态格式异常，请重新获取二维码"))?;
    let argument = Regex::new(
        r#"\A\s*(?:'((?:\\.|[^'\\])*)'|"((?:\\.|[^"\\])*)"|(-?\d+)|(null|true|false))\s*"#,
    )
    .unwrap();
    let mut rest = &captures[1];
    let mut values = Vec::new();
    while !rest.trim().is_empty() {
        let item = argument
            .captures(rest)
            .ok_or_else(|| protocol("QQ 扫码状态参数格式异常"))?;
        let value = if let Some(raw) = item.get(1).or_else(|| item.get(2)) {
            decode_callback_string(raw.as_str())?
        } else {
            item.get(3)
                .or_else(|| item.get(4))
                .unwrap()
                .as_str()
                .to_owned()
        };
        values.push(value);
        rest = &rest[item.get(0).unwrap().end()..];
        if rest.is_empty() {
            break;
        }
        rest = rest
            .strip_prefix(',')
            .ok_or_else(|| protocol("QQ 扫码状态参数分隔异常"))?;
        if rest.trim().is_empty() {
            return Err(protocol("QQ 扫码状态参数缺失"));
        }
    }
    // Only status, redirect and message are needed. Nickname and appended metadata
    // are optional, so additional arguments must not invalidate a successful scan.
    if values.len() < 5 || values[0].parse::<u32>().is_err() {
        eprintln!(
            "QQ 扫码状态解析失败：参数数目 {}，未记录响应内容",
            values.len()
        );
        return Err(protocol("QQ 扫码状态字段缺失"));
    }
    Ok(values)
}
fn decode_callback_string(raw: &str) -> Result<String, ApiError> {
    // Convert the small JS string-literal differences to a JSON string, then let
    // serde handle Unicode escapes (including UTF-16 surrogate pairs).
    let mut encoded = String::from("\"");
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            let quoted = serde_json::to_string(&ch.to_string()).unwrap();
            encoded.push_str(&quoted[1..quoted.len() - 1]);
            continue;
        }
        let escaped = chars
            .next()
            .ok_or_else(|| protocol("QQ 扫码状态转义不完整"))?;
        match escaped {
            '\'' => encoded.push('\''),
            'x' => {
                encoded.push_str("\\u00");
                for _ in 0..2 {
                    let digit = chars
                        .next()
                        .filter(char::is_ascii_hexdigit)
                        .ok_or_else(|| protocol("QQ 扫码状态转义无效"))?;
                    encoded.push(digit);
                }
            }
            'v' => encoded.push_str("\\u000b"),
            '0' => encoded.push_str("\\u0000"),
            '\n' => {}
            '\r' => {
                if chars.clone().next() == Some('\n') {
                    chars.next();
                }
            }
            _ => {
                encoded.push('\\');
                encoded.push(escaped);
            }
        }
    }
    encoded.push('"');
    serde_json::from_str(&encoded).map_err(|_| protocol("QQ 扫码状态字符串转义无效"))
}
fn checked_redirect(raw: &str) -> Result<Url, ApiError> {
    let url = Url::parse(raw).map_err(upstream)?;
    let host = url.host_str().unwrap_or("");
    if url.scheme() != "https"
        || !(host == "qq.com"
            || host.ends_with(".qq.com")
            || host == "wegame.com.cn"
            || host.ends_with(".wegame.com.cn"))
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some_and(|p| p != 443)
    {
        return Err(protocol("腾讯授权跳转地址不受支持"));
    }
    Ok(url)
}
fn image_data(bytes: &[u8]) -> Result<String, ApiError> {
    let mime = if bytes.starts_with(b"\x89PNG") {
        "image/png"
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        "image/jpeg"
    } else if bytes.starts_with(b"GIF8") {
        "image/gif"
    } else {
        return Err(protocol("腾讯未返回有效二维码图片，请重试"));
    };
    Ok(format!("data:{mime};base64,{}", STANDARD.encode(bytes)))
}

pub(crate) const LOGIN_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 Chrome/131.0.0.0 Safari/537.36";

pub async fn start() -> Result<(Attempt, Value), ApiError> {
    let jar = Arc::new(Jar::default());
    let client = Client::builder()
        .cookie_provider(jar.clone())
        .user_agent(LOGIN_AGENT)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(upstream)?;
    let mut attempt = Attempt {
        id: random_id()?,

        client,
        jar,
        qr_sig: String::new(),
        login_sig: String::new(),

        created: Instant::now(),
        last_poll: None,
    };

    let login_app = "1600001063";
    let daid = "733";
    let third_app = "0";
    let jump = "https://www.wegame.com.cn/login/callback.html?t=qq&c=0&a=0";
    let image = {
        crate::request_log::send(
            attempt
                .client
                .get("https://xui.ptlogin2.qq.com/cgi-bin/xlogin")
                .query(&[
                    ("appid", login_app),
                    ("daid", daid),
                    ("style", "33"),
                    ("login_text", "登录"),
                    ("hide_title_bar", "1"),
                    ("hide_border", "1"),
                    ("target", "self"),
                    ("s_url", jump),
                    ("pt_3rd_aid", third_app),
                    ("theme", "2"),
                ]),
        )
        .await
        .map_err(upstream)?
        .error_for_status()
        .map_err(upstream)?;
        let bytes = crate::request_log::send(
            attempt
                .client
                .get("https://xui.ptlogin2.qq.com/ssl/ptqrshow")
                .query(&[
                    ("appid", login_app),
                    ("e", "2"),
                    ("l", "M"),
                    ("s", "3"),
                    ("d", "72"),
                    ("v", "4"),
                    ("daid", daid),
                    ("pt_3rd_aid", third_app),
                    ("u1", jump),
                    ("t", &format!("0.{}", Utc::now().timestamp_millis())),
                ]),
        )
        .await
        .map_err(upstream)?
        .error_for_status()
        .map_err(upstream)?
        .bytes()
        .await
        .map_err(upstream)?;
        attempt.qr_sig = jar_value(
            &attempt.jar,
            "https://xui.ptlogin2.qq.com/ssl/ptqrshow",
            "qrsig",
        )
        .filter(|v| !v.is_empty())
        .ok_or_else(|| protocol("QQ 未返回二维码签名"))?;
        attempt.login_sig = jar_value(&attempt.jar, "https://xui.ptlogin2.qq.com/", "pt_login_sig")
            .unwrap_or_default();
        image_data(&bytes)?
    };
    let result = json!({"sessionId":attempt.id,"image":image});
    Ok((attempt, result))
}
async fn connect_wegame(a: &Attempt, jump: &str) -> Result<wegame::Account, ApiError> {
    // Only check_sig is needed to receive login cookies. WeGame's callback page
    // is not a qq.com URL and is not followed with QQ cookies.
    let url = checked_redirect(jump)?;
    let login_response = send(a.client.get(url), "接收 WeGame 登录凭据").await?;
    let skey = jar_value(&a.jar, "https://www.wegame.com.cn/", "p_skey")
        .or_else(|| jar_value(&a.jar, "https://ssl.ptlogin2.qq.com/", "p_skey"))
        .or_else(|| jar_value(&a.jar, "https://graph.qq.com/", "p_skey"))
        .ok_or_else(|| protocol("WeGame 登录签名缺失，请重新扫码"))?;
    let uin = jar_value(&a.jar, "https://www.wegame.com.cn/", "p_uin")
        .or_else(|| jar_value(&a.jar, "https://www.wegame.com.cn/", "uin"))
        .or_else(|| jar_value(&a.jar, "https://ssl.ptlogin2.qq.com/", "uin"))
        .or_else(|| jar_value(&a.jar, "https://graph.qq.com/", "uin"))
        .ok_or_else(|| protocol("WeGame 登录账号标识缺失"))?;
    let mut qq = crate::wegame::QqLogin {
        uin: uin
            .trim_start_matches('o')
            .trim_start_matches('0')
            .to_owned(),
        web: Default::default(),
        p_skey: skey,
        session: Default::default(),
        paths: Default::default(),
    };
    for key in SESSION_KEYS {
        if let Some(value) = jar_value(
            &a.jar,
            &format!("https://www.wegame.com.cn{LOGIN_PATH}"),
            key,
        ) {
            let deadline = login_response
                .cookies()
                .find(|c| c.name() == key && c.value() == value)
                .and_then(|c| login_expiry(&c));
            remember(&mut qq, key, &value, deadline)?;
            let scope = if jar_value(&a.jar, "https://www.wegame.com.cn/", key).as_deref()
                == Some(&value)
            {
                "/"
            } else {
                LOGIN_PATH
            };
            qq.paths.insert(key.into(), scope.into());
        }
    }
    drop(login_response);
    let cookie = exchange_wegame(&a.client, &mut qq, "").await?;

    wegame::candidate(&a.client, cookie, qq)
        .await
        .map_err(upstream)
}
const LOGIN_PATH: &str = "/api/middle/clientapi/auth/login_by_qq";
const SESSION_KEYS: [&str; 9] = [
    "uin",
    "p_uin",
    "skey",
    "p_skey",
    "pt4_token",
    "tgp_env",
    "tgp_user_type",
    "tgp_third_openid",
    "tgp_biz_ticket",
];

fn in_scope(path: &str, scope: &str) -> bool {
    scope.starts_with('/')
        && path
            .strip_prefix(scope)
            .is_some_and(|rest| rest.is_empty() || scope.ends_with('/') || rest.starts_with('/'))
}

// Old records prove only that the QQ cookie applied to the login endpoint.
pub(crate) fn web_cookie(qq: Option<&wegame::QqLogin>, core: &str, path: &str) -> String {
    let Some(qq) = qq else { return core.into() };
    let now = crate::now();
    let mut parts = Vec::new();
    if !core.is_empty() {
        parts.push(core.to_owned());
    }
    for (k, (v, deadline)) in &qq.session {
        if !SESSION_KEYS.contains(&k.as_str())
            || !wegame::valid_cookie_value(v)
            || deadline.is_some_and(|at| at <= now)
            || (path != LOGIN_PATH && matches!(k.as_str(), "uin" | "skey"))
        {
            continue;
        }
        let scope = qq.paths.get(k).map(String::as_str).unwrap_or(LOGIN_PATH);
        if in_scope(path, scope) {
            parts.push(format!("{k}={v}"))
        }
    }
    parts.join("; ")
}

pub(crate) fn web_headers(req: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
    req.header("Origin", "https://www.wegame.com.cn")
        .header("Accept", "*/*")
        .header("Accept-Language", "en-US,en;q=0.9,zh-CN;q=0.8,zh;q=0.7")
        .header("Priority", "u=1, i")
}

fn login_metadata(
    qq: &mut wegame::QqLogin,
    data: &Value,
    explicit: &[String],
) -> Result<(), ApiError> {
    let user_type = if data["third_type"].is_null() {
        &data["user_info"]["third_type"]
    } else {
        &data["third_type"]
    };
    for (key, source, default) in [
        ("tgp_env", &data["env"], "online"),
        ("tgp_biz_ticket", &data["tgp_biz_ticket"], ""),
        ("tgp_user_type", user_type, "0"),
        ("tgp_third_openid", &data["third_openid"], ""),
    ] {
        if explicit.iter().any(|s| s == key) {
            continue;
        }
        let value = match source {
            Value::Number(n) => n.to_string(),
            Value::String(v) if !v.is_empty() => v.clone(),
            _ => default.into(),
        };
        if !value.is_empty() && wegame::valid_cookie_value(&value) {
            remember(qq, key, &value, None)?;
            qq.paths.insert(key.into(), "/".into());
        }
    }
    Ok(())
}

fn remember(
    qq: &mut wegame::QqLogin,
    key: &str,
    value: &str,
    deadline: Option<i64>,
) -> Result<(), ApiError> {
    if !SESSION_KEYS.contains(&key) {
        return Ok(());
    }
    if value.is_empty() || deadline.is_some_and(|d| d <= crate::now()) {
        qq.session.remove(key);
        qq.paths.remove(key);
        if key == "p_skey" {
            qq.p_skey.clear();
        }
    } else if wegame::valid_cookie_value(value) {
        if matches!(key, "uin" | "p_uin")
            && value.trim_start_matches('o').trim_start_matches('0')
                != qq.uin.trim_start_matches('0')
        {
            return Err(protocol("换票会话账号不匹配"));
        }
        if key == "p_skey" {
            qq.p_skey = value.into();
        }
        qq.session.insert(key.into(), (value.into(), deadline));
    }
    Ok(())
}

fn login_expiry(c: &reqwest::cookie::Cookie<'_>) -> Option<i64> {
    c.max_age()
        .map(|d| crate::now().saturating_add(i64::try_from(d.as_secs()).unwrap_or(i64::MAX)))
        .or_else(|| {
            c.expires()
                .map(|d| chrono::DateTime::<chrono::Utc>::from(d).timestamp())
        })
}

pub(crate) fn update_session(
    qq: &mut wegame::QqLogin,
    response: &reqwest::Response,
    path: &str,
) -> Result<Vec<String>, ApiError> {
    let mut explicit = Vec::new();
    for c in response.cookies() {
        let key = c.name();
        if !SESSION_KEYS.contains(&key)
            || c.domain().is_some_and(|d| {
                !matches!(
                    d.trim_start_matches('.'),
                    "www.wegame.com.cn" | "wegame.com.cn"
                )
            })
        {
            continue;
        }
        let scope = c
            .path()
            .unwrap_or_else(|| path.rsplit_once('/').map_or("/", |v| v.0));
        if !(in_scope(path, scope) || key.starts_with("tgp_") && scope.starts_with("/api/")) {
            continue;
        }
        if !key.starts_with("tgp_") && !in_scope(LOGIN_PATH, scope) {
            continue;
        }
        let expiry = login_expiry(&c);
        let deleted = c.value().is_empty() || expiry.is_some_and(|d| d <= crate::now());
        if deleted && qq.paths.get(key).is_some_and(|p| p != scope) {
            continue;
        }
        if !deleted && !wegame::valid_cookie_value(c.value()) {
            continue;
        }
        remember(qq, key, c.value(), expiry)?;
        if !deleted {
            qq.paths.insert(key.into(), scope.to_owned());
        }
        explicit.push(key.to_owned());
    }
    Ok(explicit)
}

pub(crate) async fn exchange_wegame(
    client: &Client,
    qq: &mut crate::wegame::QqLogin,
    current: &str,
) -> Result<(String, [Option<i64>; 2]), ApiError> {
    let now = crate::now();
    if qq.p_skey.is_empty()
        || qq
            .session
            .get("p_skey")
            .and_then(|v| v.1)
            .is_some_and(|at| at <= now)
    {
        return Err(protocol("QQ 登录签名已被清除或到期"));
    }
    qq.session.retain(|_, (_, at)| at.is_none_or(|t| t > now));
    let header = web_cookie(Some(qq), current, LOGIN_PATH);
    let sent_biz = header
        .split("; ")
        .any(|field| field.starts_with("tgp_biz_ticket="));
    // The callback normalizes the JSON identifier, leaving cookie values intact.
    let wire_uin = qq.uin.trim_start_matches('0');
    if wire_uin.is_empty()
        || !wire_uin.bytes().all(|n| n.is_ascii_digit())
        || ["p_uin", "uin"].iter().any(|key| {
            qq.session
                .get(*key)
                .is_some_and(|(v, _)| v.trim_start_matches('o').trim_start_matches('0') != wire_uin)
        })
    {
        return Err(protocol("换票会话账号不匹配"));
    }
    let mut request = web_headers(client.post(wegame::service_url(LOGIN_PATH)));
    if !header.is_empty() {
        request = request.header(reqwest::header::COOKIE, header);
    }
    let response=send(request
        .header("Referer","https://www.wegame.com.cn/login/callback.html?t=qq&c=0&a=0")
        .json(&json!({"clienttype":"1000005","mappid":"10001","mcode":"","config_params":{"lang_type":0},"login_info":{"qq_info_type":6,"uin":wire_uin,"sig":qq.p_skey}})), "交换 WeGame 登录凭据").await?;
    let status = response.status().as_u16();
    // Compare only in memory. Neither the Cookie header nor login payload goes into logs.
    let [issued_id, issued_ticket] = ["tgp_id", "tgp_ticket"].map(|key| {
        response
            .cookies()
            .find(|c| c.name() == key && !c.value().is_empty())
            .map(|c| c.value().to_owned())
    });
    let biz_issued = response
        .cookies()
        .any(|c| c.name() == "tgp_biz_ticket" && !c.value().is_empty());
    let deadlines = crate::wegame::login_deadlines(&response);
    let mut next = qq.clone();
    let update = update_session(&mut next, &response, LOGIN_PATH);
    let changed = next.session != qq.session;
    eprintln!(
        "WeGame 换票 HTTP {status} 会话字段数={} 响应Cookie数={} 会话变化={changed} 携带业务票={sent_biz} 下发业务票={biz_issued}",
        qq.session.len(),
        response.cookies().count()
    );
    let data: Value = response
        .json()
        .await
        .map_err(|_| protocol(&format!("授权响应格式异常 HTTP {status}")))?;
    if integer(&data["code"]) != Some(0) {
        let code = integer(&data["code"])
            .map(|n| n.to_string())
            .unwrap_or_else(|| "缺失".into());
        eprintln!("WeGame 授权交换 HTTP {status} code={code}");
        return Err(protocol(&format!("授权交换 HTTP {status} · 业务码 {code}")));
    }
    let cookie = parse_wegame_ticket(&data, status)?;
    let compare = |issued: Option<String>, key: &str| match issued {
        None => "缺失",
        Some(v)
            if cookie
                .split("; ")
                .any(|part| part.split_once('=') == Some((key, v.as_str()))) =>
        {
            "一致"
        }
        _ => "不同",
    };
    eprintln!(
        "WeGame 签发核对 id={} ticket={}",
        compare(issued_id, "tgp_id"),
        compare(issued_ticket, "tgp_ticket")
    );
    login_metadata(&mut next, &data["data"], &update?)?;
    *qq = next;
    Ok((cookie, deadlines))
}

fn parse_wegame_ticket(data: &Value, status: u16) -> Result<String, ApiError> {
    if let Some(result) = data.pointer("/data/result")
        && integer(result) != Some(0)
    {
        let code = integer(result)
            .map(|n| n.to_string())
            .unwrap_or_else(|| "非数值".into());
        let reason = format!("授权交换 HTTP {status} · code=0 · data.result={code}");
        eprintln!("WeGame {reason}");
        return Err(protocol(&reason));
    }
    let kind = |field: Option<&Value>| match field {
        None => "缺失",
        Some(Value::Null) => "null",
        Some(Value::String(s)) if s.is_empty() => "空字符串",
        Some(Value::String(_)) => "字符串",
        Some(Value::Number(_)) => "数字",
        Some(Value::Object(_)) => "对象",
        Some(Value::Bool(_)) => "布尔",
        Some(Value::Array(_)) => "数组",
    };
    let id = data.pointer("/data/user_id");
    let ticket = data.pointer("/data/wt");
    let parsed = id.and_then(|v| {
        v.as_str()
            .map(str::to_owned)
            .or_else(|| v.as_u64().map(|n| n.to_string()))
    });
    let cookie = parsed.and_then(|v| crate::wegame::ticket_cookie(&v, ticket?.as_str()?));
    cookie.ok_or_else(|| {
        let reason = format!(
            "授权响应不完整 HTTP {status} · code=0 · data={} · user_id={} · wt={}",
            kind(data.get("data")),
            kind(id),
            kind(ticket)
        );
        eprintln!("WeGame {reason}");
        protocol(&reason)
    })
}

#[test]
fn ticket_diagnostic_never_includes_values() {
    assert!(
        parse_wegame_ticket(
            &json!({"data":{"result":1,"user_id":123,"wt":"candidate"}}),
            200
        )
        .is_err()
    );
    let (_, Json(body)) = parse_wegame_ticket(&json!({"data":{"wt":"secret"}}), 200).unwrap_err();
    assert!(body.to_string().contains("user_id=缺失"));
    assert!(!body.to_string().contains("secret"));
    assert!(parse_wegame_ticket(&json!({"data":{"user_id":123,"wt":"ticket"}}), 200).is_ok());
}

pub async fn poll(a: &mut Attempt) -> Result<Option<wegame::Account>, ApiError> {
    if a.created.elapsed() > Duration::from_secs(300) {
        return Err(protocol("二维码已过期"));
    }
    if a.last_poll
        .is_some_and(|t| t.elapsed() < Duration::from_secs(2))
    {
        return Ok(None);
    }
    a.last_poll = Some(Instant::now());
    let login_app = "1600001063";
    let daid = "733";
    let third_app = "0";
    let jump = "https://www.wegame.com.cn/login/callback.html?t=qq&c=0&a=0";
    let body = send(
        a.client
            .get("https://ssl.ptlogin2.qq.com/ptqrlogin")
            .query(&[
                ("u1", jump),
                ("ptqrtoken", &hash(0, &a.qr_sig).to_string()),
                ("ptredirect", "0"),
                ("h", "1"),
                ("t", "1"),
                ("g", "1"),
                ("from_ui", "1"),
                ("ptlang", "2052"),
                ("action", &format!("0-0-{}", Utc::now().timestamp_millis())),
                ("js_ver", "25040111"),
                ("js_type", "1"),
                ("login_sig", &a.login_sig),
                ("pt_uistyle", "40"),
                ("aid", login_app),
                ("daid", daid),
                ("pt_3rd_aid", third_app),
                ("pt_js_version", "530c3f68"),
            ]),
        "查询 QQ 扫码状态",
    )
    .await?
    .text()
    .await
    .map_err(|e| network_error("查询 QQ 扫码状态", e))?;
    let fields = callback_args(&body)?;

    match fields.first().map(String::as_str) {
        Some("66" | "67") => Ok(None),
        Some("0") => Ok(Some(
            connect_wegame(a, fields.get(2).ok_or_else(|| protocol("未返回跳转地址"))?).await?,
        )),
        _ => Err(protocol("二维码已失效，请重新扫码")),
    }
}
use chrono::Utc;

#[test]
fn session_scope_and_expiry() {
    let mut qq: wegame::QqLogin =
        serde_json::from_value(json!({"uin":"123","p_skey":"old"})).unwrap();
    let response = reqwest::Response::from(
        axum::http::Response::builder()
            .header(
                "set-cookie",
                "p_skey=new; Domain=.wegame.com.cn; Path=/; Max-Age=600",
            )
            .header("set-cookie", "skey=bad; Domain=qq.com; Path=/")
            .header("set-cookie", "p_uin=o998; Path=/api/other")
            .header("set-cookie", "third=bad; Path=/")
            .body("")
            .unwrap(),
    );
    update_session(&mut qq, &response, LOGIN_PATH).unwrap();
    assert_eq!(qq.session.len(), 1);
    assert_eq!(qq.p_skey, "new");
    assert!(qq.session["p_skey"].1.unwrap() > crate::now());
    assert!(remember(&mut qq, "uin", "o456", None).is_err());
    remember(&mut qq, "p_skey", "deleted", Some(0)).unwrap();
    assert!(qq.session.is_empty() && qq.p_skey.is_empty());
}

#[test]
fn internal_code_is_safe() {
    for (v, expected) in [
        (json!("-9001"), "-9001"),
        (json!({"message":"secret"}), "非数值"),
    ] {
        let (_, Json(e)) =
            parse_wegame_ticket(&json!({"data":{"result":v,"wt":"secret"}}), 200).unwrap_err();
        assert!(e.to_string().contains(expected));
        assert!(!e.to_string().contains("secret"));
    }
}

#[test]
fn business_session_scope_expiry_and_deletion() {
    let mut qq:wegame::QqLogin=serde_json::from_value(json!({"uin":"123","p_skey":"sig","session":{"p_skey":["sig",null],"skey":["private",null]}})).unwrap();
    let path = "/api/v1/wegame.pallas.dfm.DfmBattle/GetRoleInfo";
    let core = "tgp_id=42; tgp_ticket=game";
    assert_eq!(web_cookie(Some(&qq), core, path), core);
    let response = reqwest::Response::from(
        axum::http::Response::builder()
            .header(
                "set-cookie",
                "tgp_biz_ticket=active==; Domain=.wegame.com.cn; Path=/api/v1; Secure; HttpOnly",
            )
            .header(
                "set-cookie",
                "tgp_biz_ticket=other; Domain=not-wegame.com.cn; Path=/",
            )
            .header("set-cookie", "p_uin=o000123; Path=/")
            .header("set-cookie", "pt4_token=legit; Path=/")
            .header("set-cookie", "skey=private; Path=/")
            .header("set-cookie", "other=ignored; Path=/")
            .body("")
            .unwrap(),
    );
    let explicit = update_session(&mut qq, &response, LOGIN_PATH).unwrap();
    login_metadata(
        &mut qq,
        &json!({"tgp_biz_ticket":"fallback","third_openid":"123","third_type":0}),
        &explicit,
    )
    .unwrap();
    let sent = web_cookie(Some(&qq), core, path);
    assert!(sent.contains("tgp_biz_ticket=active=="));
    assert!(sent.contains("p_uin=o000123"));
    assert!(sent.contains("pt4_token=legit"));
    assert!(!sent.contains("private") && !sent.contains("ignored"));
    assert!(!web_cookie(Some(&qq), core, LOGIN_PATH).contains("tgp_biz_ticket"));
    assert!(!web_cookie(Some(&qq), core, "/api/v11/role").contains("tgp_biz_ticket"));
    qq.session.get_mut("pt4_token").unwrap().1 = Some(2);
    let deleted = reqwest::Response::from(
        axum::http::Response::builder()
            .header("set-cookie", "tgp_biz_ticket=gone; Max-Age=0; Path=/api/v1")
            .body("")
            .unwrap(),
    );
    update_session(&mut qq, &deleted, path).unwrap();
    assert!(!qq.session.contains_key("tgp_biz_ticket"));
    assert!(!web_cookie(Some(&qq), core, path).contains("pt4_token"));
    assert_eq!(web_cookie(None, core, path), core);
}
