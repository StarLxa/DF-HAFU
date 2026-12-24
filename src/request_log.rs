//! One JSON line per HTTP exchange. Only allowlisted metadata crosses the writer queue.
use axum::{
    body::Bytes,
    extract::{MatchedPath, Request},
    middleware::Next,
    response::Response,
};
use chrono::{FixedOffset, Utc};
use reqwest::{RequestBuilder, Response as Upstream};
use serde_json::{Value, json};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{OnceLock, mpsc},
    time::Instant,
};

static WRITER: OnceLock<mpsc::SyncSender<(String, String)>> = OnceLock::new();
tokio::task_local! { static TRACE: (String, &'static str); }

fn beijing(at: chrono::DateTime<Utc>) -> String {
    at.with_timezone(&FixedOffset::east_opt(8 * 3600).unwrap())
        .to_rfc3339_opts(chrono::SecondsFormat::Millis, false)
}

struct Daily {
    dir: PathBuf,
    current: Option<(String, File)>,
}

impl Daily {
    fn write(&mut self, day: &str, line: &str) -> io::Result<()> {
        if self.current.as_ref().is_none_or(|(d, _)| d != day) {
            let mut options = OpenOptions::new();
            options.create(true).append(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let file = options.open(self.dir.join(format!("{day}.log")))?;
            self.current = Some((day.to_owned(), file));
        }
        self.current.as_mut().unwrap().1.write_all(line.as_bytes())
    }
}

pub fn start(dir: &Path) {
    let dir = dir.join("logs");
    let (tx, rx) = mpsc::sync_channel::<(String, String)>(2048);
    std::thread::spawn(move || {
        let mut writer = Daily { dir, current: None };
        for (day, line) in rx {
            let result = (|| {
                if writer.current.is_none() {
                    fs::create_dir_all(&writer.dir)?;
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::PermissionsExt;
                        fs::set_permissions(&writer.dir, fs::Permissions::from_mode(0o700))?;
                    }
                }
                writer.write(&day, &line)
            })();
            if let Err(e) = result {
                writer.current = None;
                eprintln!("请求日志写入失败 {:?} {}", e.kind(), line.trim_end());
            }
        }
    });
    WRITER.set(tx).expect("请求日志重复初始化");
}

fn new_trace() -> String {
    let mut bytes = [0; 8];
    getrandom::fill(&mut bytes).expect("系统随机数不可用");
    format!("{:016x}", u64::from_le_bytes(bytes))
}

pub fn task<F: Future>(source: &'static str, f: F) -> impl Future<Output = F::Output> {
    TRACE.scope((new_trace(), source), f)
}

pub struct Record {
    start: Instant,
    data: Value,
}

impl Record {
    fn new(direction: &str, method: &str, endpoint: &str) -> Self {
        let (trace, source) = TRACE
            .try_with(Clone::clone)
            .unwrap_or_else(|_| (new_trace(), "worker"));
        let method = match method {
            "GET" | "HEAD" | "POST" | "PUT" | "DELETE" | "PATCH" | "OPTIONS" | "TRACE"
            | "CONNECT" => method,
            _ => "OTHER",
        };
        Self {
            start: Instant::now(),
            data: json!({
                "trace":trace,"source":source,"direction":direction,"method":method,
                "endpoint":endpoint,"status":null,"error":"cancelled",
            }),
        }
    }

    fn status(&mut self, status: u16) {
        self.data["status"] = json!(status);
        self.data.as_object_mut().unwrap().remove("error");
    }
    fn error(&mut self, e: &reqwest::Error) {
        self.data["error"] = json!(if e.is_timeout() {
            "timeout"
        } else if e.is_connect() {
            "connect"
        } else if e.is_decode() {
            "decode"
        } else if e.is_builder() {
            "build"
        } else {
            "transport"
        });
    }

    fn business(&mut self, body: &Value) {
        for (name, path) in [
            ("code", "/code"),
            ("result", "/result"),
            ("data_result", "/data/result"),
            ("error_code", "/result/error_code"),
        ] {
            if let Some(n) = body
                .pointer(path)
                .and_then(integer)
                .and_then(|n| i32::try_from(n).ok())
            {
                self.data[name] = json!(n);
            }
        }
        if self.data["endpoint"] == "GetRoleInfo"
            && let Some(id) = body.pointer("/role_info/openid").and_then(Value::as_str)
        {
            self.data["role"] = json!(mask(id));
        }
        if self.data["endpoint"] == "checklogin" {
            let data = &body["data"];
            for k in ["uin", "tgpid"] {
                self.data[k] = json!(match data.get(k) {
                    None => "missing",
                    Some(Value::Null) => "null",
                    Some(Value::Number(n)) if n.is_u64() => "integer",
                    Some(Value::String(s)) if s.is_empty() => "empty",
                    Some(Value::String(s)) if s.bytes().all(|b| b.is_ascii_digit()) => "digits",
                    Some(Value::String(_)) => "string",
                    _ => "other",
                });
            }
            for k in ["biz_init_time", "biz_valid_time", "biz_refresh_time"] {
                if let Some(n) = integer(&data[k]).filter(|v| (0..253402300800).contains(v)) {
                    self.data[k] = json!(n);
                }
            }
        }
    }
    pub fn role_check(&mut self) {
        // The web response is complete. Exclude the subsequent role request
        // from this request's elapsed time and timestamp.
        self.data["at"] = json!(beijing(Utc::now()));
        self.data["ms"] = json!(self.start.elapsed().as_millis() as u64);
        self.data["role_check"] = json!(true);
    }
    pub fn applied(&mut self, change: Option<&str>) {
        self.data["biz_update"] = json!(change);
        self.data["session_applied"] = json!(true);
    }
}

fn integer(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_str()?.parse().ok())
}

impl Drop for Record {
    fn drop(&mut self) {
        let Some(writer) = WRITER.get() else { return };
        if self.data["at"].is_null() {
            self.data["at"] = json!(beijing(Utc::now()));
            self.data["ms"] = json!(self.start.elapsed().as_millis() as u64);
        }
        let at = self.data["at"].as_str().unwrap();
        let line = format!("{}\n", self.data);
        if let Err(e) = writer.send((at[..10].to_owned(), line)) {
            eprintln!("请求日志线程不可用 {}", e.0.1.trim_end());
        }
    }
}

fn route(req: &Request) -> &str {
    let path = req.uri().path();
    match req
        .extensions()
        .get::<MatchedPath>()
        .map(MatchedPath::as_str)
    {
        Some("/api/{op}") => match path.strip_prefix("/api/").unwrap_or("") {
            "home" | "view" | "available" | "register" | "login" | "logout" | "challenge"
            | "questions" | "recover" | "unlock" | "me" | "settings" | "password" | "security"
            | "questions-edit" | "revoke" | "close" | "restore" | "admin" | "manage" | "edit"
            | "goal" | "adjust" | "archive" | "dismiss" | "history" | "include" | "range"
            | "rules" | "qr" | "poll" | "confirm" | "cancel" | "disconnect" | "sync" | "verify"
            | "backup" | "auth-check" | "auth-refresh" => path,
            _ => "/api/{op}",
        },
        Some(template) => template,
        None => match path {
            "/" | "/login" | "/register" | "/recover" | "/dashboard" | "/admin" => path,
            p if p.starts_with("/u/") => "/u/{name}",
            p if p.starts_with("/admin/") => "/admin/{page}",
            p if p.starts_with("/dashboard/") => "/dashboard/{page}",
            _ => "/{other}",
        },
    }
}

pub async fn incoming(req: Request, next: Next) -> Response {
    task("http", async move {
        let mut log = Record::new("in", req.method().as_str(), route(&req));
        let response = next.run(req).await;
        log.status(response.status().as_u16());
        response
    })
    .await
}

// Never serialize URLs, callback paths, headers, payloads or raw error strings.
fn endpoint(path: &str) -> &'static str {
    match path.rsplit('/').next().unwrap_or("") {
        "checklogin" => "checklogin",
        "GetRoleInfo" => "GetRoleInfo",
        "GetBattleList" => "GetBattleList",
        "VerifyRecongnition" => "VerifyRecongnition",
        "login_by_qq" => "login_by_qq",
        "xlogin" => "xlogin",
        "ptqrshow" => "ptqrshow",
        "ptqrlogin" => "ptqrlogin",
        "map" => "map",
        "agentInfo" => "agentInfo",
        _ => "login_callback",
    }
}

fn mask(value: &str) -> String {
    if value.len() < 20 || !value.is_ascii() {
        return "****".into();
    }
    format!("{}****{}", &value[..4], &value[value.len() - 4..])
}

pub struct LoggedResponse {
    inner: Upstream,
    log: Record,
}

impl std::ops::Deref for LoggedResponse {
    type Target = Upstream;
    fn deref(&self) -> &Upstream {
        &self.inner
    }
}

pub async fn send(builder: RequestBuilder) -> Result<LoggedResponse, reqwest::Error> {
    let (client, built) = builder.build_split();
    let req = built.inspect_err(|e| Record::new("out", "OTHER", "build").error(e))?;
    let mut log = Record::new("out", req.method().as_str(), endpoint(req.url().path()));
    if log.data["endpoint"] == "checklogin" {
        log.data["session_applied"] = json!(false);
    }
    if let Some(header) = req.headers().get("cookie").and_then(|v| v.to_str().ok()) {
        for field in header.split(';') {
            if let Some((key @ ("tgp_ticket" | "tgp_biz_ticket"), value)) =
                field.trim().split_once('=')
            {
                log.data["sent"][key] = json!(mask(value));
            }
        }
    }
    let inner = client.execute(req).await.inspect_err(|e| log.error(e))?;
    log.status(inner.status().as_u16());
    for c in inner.cookies() {
        if matches!(c.name(), "tgp_ticket" | "tgp_biz_ticket") {
            let cleared = c.value().is_empty()
                || c.max_age().is_some_and(|a| a.is_zero())
                || c.max_age().is_none()
                    && c.expires()
                        .is_some_and(|t| t <= std::time::SystemTime::now());
            log.data["received"][c.name()] = if cleared {
                json!("cleared")
            } else {
                json!(mask(c.value()))
            };
        }
    }
    Ok(LoggedResponse { inner, log })
}

impl LoggedResponse {
    pub fn error_for_status(self) -> Result<Self, reqwest::Error> {
        self.inner.error_for_status_ref()?;
        Ok(self)
    }
    pub async fn json_traced(mut self) -> Result<(Value, Record), reqwest::Error> {
        let data = self.inner.json().await.inspect_err(|e| self.log.error(e))?;
        self.log.business(&data);
        Ok((data, self.log))
    }
    pub async fn json(self) -> Result<Value, reqwest::Error> {
        self.json_traced().await.map(|(body, _)| body)
    }
    pub async fn text(mut self) -> Result<String, reqwest::Error> {
        self.inner.text().await.inspect_err(|e| self.log.error(e))
    }
    pub async fn bytes(mut self) -> Result<Bytes, reqwest::Error> {
        self.inner.bytes().await.inspect_err(|e| self.log.error(e))
    }
    pub async fn chunk(&mut self) -> Result<Option<Bytes>, reqwest::Error> {
        self.inner.chunk().await.inspect_err(|e| self.log.error(e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn midnight_and_restart_append() {
        let dir = std::env::temp_dir().join(format!("hafu-log-{}", new_trace()));
        fs::create_dir(&dir).unwrap();
        let mut writer = Daily {
            dir: dir.clone(),
            current: None,
        };
        let at = chrono::DateTime::parse_from_rfc3339("2026-12-15T15:59:59Z")
            .unwrap()
            .to_utc();
        let (a, b) = (beijing(at), beijing(at + chrono::Duration::seconds(1)));
        writer.write(&a[..10], "one\n").unwrap();
        writer.write(&b[..10], "two\n").unwrap();
        writer.current = None;
        writer.write(&b[..10], "three\n").unwrap();
        assert_eq!(
            fs::read_to_string(dir.join("2026-12-15.log")).unwrap(),
            "one\n"
        );
        assert_eq!(
            fs::read_to_string(dir.join("2026-12-16.log")).unwrap(),
            "two\nthree\n"
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn missing_identity_still_logs_masked_response() {
        use axum::{Json, Router, routing::get};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let route=Router::new().route("/checklogin",get(||async {
            ([("set-cookie","tgp_biz_ticket=abcd-private-value-efgh; Path=/")],
             Json(json!({"result":"1","data":{"uin":123456789,"biz_valid_time":"7200","token":"private"}})))
        }));
        let handle = tokio::spawn(async move { axum::serve(listener, route).await.unwrap() });
        let (_, mut record) = send(
            reqwest::Client::new()
                .get(format!("http://{addr}/checklogin?q=private"))
                .header(
                    "cookie",
                    "tgp_ticket=abcd-private-token-xyzw; p_skey=private",
                ),
        )
        .await
        .unwrap()
        .json_traced()
        .await
        .unwrap();
        assert_eq!(record.data["status"], 200);
        assert_eq!(record.data["received"]["tgp_biz_ticket"], "abcd****efgh");
        assert_eq!(record.data["sent"]["tgp_ticket"], "abcd****xyzw");
        assert_eq!(record.data["uin"], "integer");
        assert_eq!(record.data["tgpid"], "missing");
        assert_eq!(record.data["session_applied"], false);
        assert_eq!(record.data["biz_valid_time"], 7200);
        assert_eq!(record.data["result"], 1);
        assert_eq!(mask("too-short"), "****");
        assert!(!record.data.to_string().contains("private"));
        assert!(!record.data.to_string().contains("123456789"));
        record.applied(Some("已更换"));
        assert_eq!(record.data["session_applied"], true);
        handle.abort();
    }
}
