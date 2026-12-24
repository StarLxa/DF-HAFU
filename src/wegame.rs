mod maintenance;
pub use maintenance::Maintenance;
mod web_session;
use crate::{App, Failure};
use chrono::{DateTime, FixedOffset, NaiveDateTime, Utc};
use reqwest::{Client, RequestBuilder, Response, header::COOKIE};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::HashSet, time::Duration};
#[derive(Deserialize, Serialize)]
pub struct Match {
    pub match_id: String,
    pub match_time: DateTime<Utc>,
    pub map_name: String,
    pub is_escape: bool,
    pub net_gain: i64,
    #[serde(default)]
    pub agent: Option<u32>,
    #[serde(default)]
    pub kills: Option<u32>,
    #[serde(default)]
    pub seconds: Option<u32>,
    #[serde(default)]
    pub started: Option<i64>,
    pub gain: Option<i64>,
}

// The web API's request size and the number of rows consumed by its UI differ.
const DISPLAY_ROWS: usize = 7;
const MAX_PAGES: usize = 50;
fn battle_body(openid: &str, area: u32, account_type: u32, after: Option<&str>) -> Value {
    json!({"from_src":"df_web","size":5,"queue":"sol","filters":[],"openid":openid,
            "area":area,"account_type":account_type,"after":after})
}
fn role_body() -> Value {
    json!({"from_src":"df_web","account_type":1,"area":36})
}
fn next_page_delay() -> Duration {
    let mut bytes = [0; 4];
    getrandom::fill(&mut bytes).expect("系统随机数不可用");
    Duration::from_millis(500 + u64::from(u32::from_ne_bytes(bytes) % 501))
}

#[derive(Deserialize, Serialize)]
struct PendingPage {
    cutoff: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    latest_room: Option<String>,
    at: i64,
    rows: Vec<Match>,
    cursor: Option<String>,
    seen: HashSet<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum TextOrInt {
    Text(String),
    Int(i64),
    Unsigned(u64),
}

impl TextOrInt {
    fn text(&self) -> String {
        match self {
            Self::Text(value) => value.clone(),
            Self::Int(value) => value.to_string(),
            Self::Unsigned(value) => value.to_string(),
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Battle {
    room_id: TextOrInt,
    dt_event_time: String,
    map_id: TextOrInt,
    game_result: TextOrInt,
    #[serde(rename = "ProfitLoss")]
    profit_loss: TextOrInt,
    #[serde(default, rename = "gainedPrice")]
    gained_price: Option<TextOrInt>,
    #[serde(default)]
    armed_force_id: Option<TextOrInt>,
    #[serde(default)]
    kill_player: Option<TextOrInt>,
    #[serde(default)]
    game_time: Option<TextOrInt>,
    #[serde(default)]
    start_time: Option<TextOrInt>,
}

pub(crate) fn parse_time(value: &str) -> Result<DateTime<Utc>, Failure> {
    if let Ok(time) = DateTime::parse_from_rfc3339(value) {
        return Ok(time.to_utc());
    }
    let local = NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S%.f")?;
    Ok(local
        .and_local_timezone(FixedOffset::east_opt(8 * 3600).unwrap())
        .single()
        .ok_or("无效战绩时间")?
        .to_utc())
}

fn page(payload: &Value) -> Result<(Vec<Match>, Option<String>), Failure> {
    page_until(payload, None)
}

fn page_until(
    payload: &Value,
    latest_room: Option<&str>,
) -> Result<(Vec<Match>, Option<String>), Failure> {
    if let Some(code) = payload.pointer("/result/error_code")
        && code.as_i64() != Some(0)
        && code.as_str() != Some("0")
    {
        return Err("WeGame 返回业务错误，请检查凭证和角色参数".into());
    }
    let rows = [
        "/sols",
        "/data/sols",
        "/data/data/sols",
        "/data/data/data",
        "/data/data",
        "/data",
    ]
    .into_iter()
    .find_map(|path| payload.pointer(path).filter(|value| value.is_array()))
    .ok_or("WeGame 响应缺少烽火地带战绩列表")?;
    let mut visible = rows
        .as_array()
        .unwrap()
        .iter()
        .filter(|row| row["mapId"].as_u64() != Some(80));
    let mut battles = Vec::with_capacity(DISPLAY_ROWS);
    let mut reached_at = None;
    for row in visible.by_ref().take(DISPLAY_ROWS) {
        // Refresh corrections to the known room and keep other games settled
        // at the same time. Older rows need no decoding or database writes.
        if reached_at.is_some() && row["dtEventTime"].as_str() != reached_at {
            break;
        }
        let battle = Battle::deserialize(row)?;
        if latest_room.is_some_and(|room| battle.room_id.text() == room) {
            reached_at = row["dtEventTime"].as_str();
        }
        battles.push(battle);
    }
    // The lookahead is never imported here, but its ID can save a whole request.
    let cursor = if reached_at.is_some() {
        None
    } else {
        visible
            .next()
            .filter(|next| {
                !latest_room.is_some_and(|room| {
                    TextOrInt::deserialize(&next["roomId"]).is_ok_and(|id| id.text() == room)
                })
            })
            .and_then(|_| battles.last())
            .map(|b| b.dt_event_time.clone())
    };
    let matches = battles
        .into_iter()
        .map(|battle| {
            Ok(Match {
                agent: battle
                    .armed_force_id
                    .and_then(|v| v.text().parse().ok())
                    .filter(|n| *n > 0),
                kills: battle.kill_player.and_then(|v| v.text().parse().ok()),
                seconds: battle.game_time.and_then(|v| v.text().parse().ok()),
                started: battle
                    .start_time
                    .and_then(|v| v.text().parse().ok())
                    .filter(|t| (1..=253402300799_i64).contains(t)),
                match_id: battle.room_id.text(),
                match_time: parse_time(&battle.dt_event_time)?,
                map_name: battle.map_id.text(),
                is_escape: battle.game_result.text().parse::<i64>()? == 0,
                net_gain: battle.profit_loss.text().parse::<i64>()?,
                gain: battle
                    .gained_price
                    .map(|v| v.text().parse::<i64>())
                    .transpose()?,
            })
        })
        .collect::<Result<_, Failure>>()?;
    Ok((matches, cursor))
}

#[cfg(test)]
pub(crate) fn decode(payload: Value) -> Result<Vec<Match>, Failure> {
    if payload.is_array() {
        Ok(serde_json::from_value(payload)?)
    } else {
        Ok(page(&payload)?.0)
    }
}

const LOGIN_EXPIRED: &str = "WeGame 登录已过期，请在后台重新扫码连接";

const COOKIE_NAMES: [&str; 2] = ["tgp_id", "tgp_ticket"];

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct QqLogin {
    pub uin: String,
    #[serde(default)]
    pub web: web_session::WebCheck,
    pub p_skey: String,
    #[serde(default)]
    pub session: std::collections::BTreeMap<String, (String, Option<i64>)>,
    #[serde(default)]
    pub paths: std::collections::BTreeMap<String, String>,
}

#[derive(Deserialize, Serialize)]
pub struct Account {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pending: Option<PendingPage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    initial_asset: Option<Value>,
    cookie: String,
    openid: String,
    area: u32,
    account_type: u32,
    #[serde(default)]
    qq: Option<QqLogin>,
    #[serde(default)]
    cookies_expire_at: [Option<i64>; 2],
    #[serde(default)]
    logged_in_at: Option<i64>,
    #[serde(default)]
    refreshed_at: Option<i64>,
    #[serde(default)]
    expired_at: Option<i64>,
    #[serde(default)]
    refresh_failed_at: Option<i64>,
    #[serde(default)]
    diagnostics: Diagnostics,
    #[serde(default)]
    checked_at: Option<i64>,
}
#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
struct Diagnostics {
    name: Option<String>,
    events: std::collections::BTreeMap<String, u32>,
    failures: u32,
    error: Option<String>,
    check: Option<String>,
    last_battle: Option<i64>,
}

impl Account {
    fn clear_failure(&mut self) {
        self.expired_at = None;
        self.refresh_failed_at = None;
        self.diagnostics.failures = 0;
        self.diagnostics.error = None;
    }
}

pub(crate) fn login_deadlines(response: &Response) -> [Option<i64>; 2] {
    let now = Utc::now().timestamp();
    COOKIE_NAMES.map(|name| {
        response
            .cookies()
            .filter(|c| c.name() == name && c.path() == Some("/") && !c.value().is_empty())
            .filter_map(|c| {
                c.max_age()
                    .map(|age| now.saturating_add(age.as_secs().try_into().unwrap_or(i64::MAX)))
                    .or_else(|| c.expires().map(|t| DateTime::<Utc>::from(t).timestamp()))
            })
            .find(|at| *at > now)
    })
}

fn check_result(data: &Value) -> Result<(), Failure> {
    if data
        .pointer("/result/error_code")
        .is_some_and(|v| v.as_i64() == Some(8000022) || v.as_str() == Some("8000022"))
    {
        return Err("WeGame 要求安全验证，请在 WeGame 官方战绩页完成验证后再同步；已保存的对局和欠款不受影响".into());
    }
    if is_expired(data) {
        return Err(LOGIN_EXPIRED.into());
    }
    if let Some(code) = data.pointer("/result/error_code")
        && code.as_i64() != Some(0)
        && code.as_str() != Some("0")
    {
        return Err(format!(
            "WeGame 返回业务错误（代码 {}），请在 WeGame 官方战绩页确认登录及角色状态",
            code
        )
        .into());
    }
    Ok(())
}
fn is_expired(data: &Value) -> bool {
    data.pointer("/result/error_code")
        .is_some_and(|v| v.as_i64() == Some(8025004) || v.as_str() == Some("8025004"))
}

fn cookie_value<'a>(cookie: &'a str, name: &str) -> Option<&'a str> {
    cookie.split(';').find_map(|part| {
        let (key, value) = part.trim().split_once('=')?;
        (key == name && !value.is_empty()).then_some(value)
    })
}

pub(crate) fn valid_cookie_value(value: &str) -> bool {
    !value.is_empty()
        && value
            .bytes()
            .all(|b| matches!(b, 0x21 | 0x23..=0x2b | 0x2d..=0x3a | 0x3c..=0x5b | 0x5d..=0x7e))
}

pub(crate) fn ticket_cookie(id: &str, ticket: &str) -> Option<String> {
    (valid_cookie_value(id) && valid_cookie_value(ticket))
        .then(|| format!("tgp_id={id}; tgp_ticket={ticket}"))
}

fn cookie_updates(
    response: &Response,
    auth: &Account,
    now: i64,
) -> Option<(String, [Option<i64>; 2])> {
    let mut values = COOKIE_NAMES.map(|name| cookie_value(&auth.cookie, name).map(str::to_owned));
    let mut deadlines = auth.cookies_expire_at;
    for cookie in response.cookies() {
        let Some(index) = COOKIE_NAMES.iter().position(|name| *name == cookie.name()) else {
            continue;
        };
        if cookie.path() != Some("/")
            || cookie.domain().is_some_and(|domain| {
                !["wegame.com.cn", "www.wegame.com.cn"]
                    .iter()
                    .any(|allowed| domain.trim_start_matches('.').eq_ignore_ascii_case(allowed))
            })
        {
            continue;
        }
        let deadline = cookie
            .max_age()
            .map(|age| now.saturating_add(age.as_secs().try_into().unwrap_or(i64::MAX)))
            .or_else(|| {
                cookie
                    .expires()
                    .map(|expiry| DateTime::<Utc>::from(expiry).timestamp())
            });
        if cookie.value().is_empty() || deadline.is_some_and(|at| at <= now) {
            values[index] = None;
            deadlines[index] = None;
        } else if valid_cookie_value(cookie.value()) {
            values[index] = Some(cookie.value().to_owned());
            deadlines[index] = deadline;
        }
    }
    let old = COOKIE_NAMES.map(|name| cookie_value(&auth.cookie, name));
    if values.each_ref().map(|value| value.as_deref()) == old && deadlines == auth.cookies_expire_at
    {
        return None;
    }
    let cookie = COOKIE_NAMES
        .iter()
        .zip(values)
        .filter_map(|(name, value)| value.map(|value| format!("{name}={value}")))
        .collect::<Vec<_>>()
        .join("; ");
    Some((cookie, deadlines))
}

async fn send(request: RequestBuilder) -> Result<crate::request_log::LoggedResponse, Failure> {
    Ok(crate::request_log::send(request)
        .await
        .map_err(|_| "WeGame 连接失败，请重试")?)
}

async fn response_json(response: crate::request_log::LoggedResponse) -> Result<Value, Failure> {
    if response.status().as_u16() == 429 {
        return Err("请求受限".into());
    }
    Ok(response
        .error_for_status()
        .map_err(|_| "WeGame 请求失败，请重新连接战绩账号")?
        .json()
        .await
        .map_err(|_| "WeGame 返回格式异常")?)
}

#[cfg(test)]
pub static TEST_ENDPOINT: std::sync::OnceLock<String> = std::sync::OnceLock::new();
pub fn service_url(path: &str) -> String {
    #[cfg(test)]
    let host = TEST_ENDPOINT.get().expect("tests only use loopback");
    #[cfg(not(test))]
    let host = "https://www.wegame.com.cn";
    format!("{host}{path}")
}
enum WeGameRequest<'a> {
    Battle { method: &'a str, body: &'a Value },
    Verify(&'a Verification),
}

impl WeGameRequest<'_> {
    async fn send(
        &self,
        client: &Client,
        core: &str,
        mut session: Option<QqLogin>,
    ) -> Result<(crate::request_log::LoggedResponse, Option<QqLogin>), Failure> {
        let path = match self {
            Self::Battle { method, .. } => format!("/api/v1/wegame.pallas.dfm.DfmBattle/{method}"),
            Self::Verify(_) => {
                "/api/v1/wegame.platform.game.AccessControl/VerifyRecongnition".to_owned()
            }
        };
        let cookie = crate::delta::web_cookie(session.as_ref(), core, &path);
        if let Self::Battle {
            method: "GetBattleList",
            ..
        } = self
            && let Some(q) = session.as_mut()
        {
            q.battle_sent(&cookie);
        }
        let request = crate::delta::web_headers(client.post(service_url(&path)))
            .header(COOKIE, cookie)
            .header(
                "Referer",
                "https://www.wegame.com.cn/helper/df/score-detail/?",
            )
            .header("trpc-caller", "wegame.pallas.web.DfmBattle");
        let request=match self{
            Self::Battle{body,..}=>request.json(body),
            Self::Verify(input)=>request.json(&json!({"tgp_id":cookie_value(core, "tgp_id"),"ticket":input.ticket,"randstr":input.randstr,"app_id":"DfmBattle","from_src":"df_helper"}))
        };
        let response = send(request).await?;
        if let Some(q) = session.as_mut() {
            crate::delta::update_session(q, &response, &path).map_err(|_| "会话账号不匹配")?;
        }
        Ok((response, session))
    }
}

async fn request(
    session: Option<&mut Session<'_>>,
    client: &Client,
    cookie: &str,
    mut qq: Option<&mut QqLogin>,
    method: &str,
    body: Value,
) -> Result<Value, Failure> {
    let call = WeGameRequest::Battle {
        method,
        body: &body,
    };
    let data = match session {
        Some(session) => session.call(call).await?,
        None => {
            let (response, next) = call.send(client, cookie, qq.as_deref().cloned()).await?;
            if let (Some(q), Some(next)) = (qq.as_deref_mut(), next.as_ref()) {
                q.web = next.web.clone();
            }
            let data = response_json(response).await?;
            check_result(&data)?;
            if let (Some(q), Some(next)) = (qq, next) {
                *q = next;
            }
            return Ok(data);
        }
    };
    check_result(&data)?;
    Ok(data)
}

fn role_openid(data: &Value) -> Result<String, Failure> {
    Ok([
        "/role_info/openid",
        "/data/openid",
        "/data/data/openid",
        "/data/OpenId",
    ]
    .into_iter()
    .find_map(|p| {
        data.pointer(p)
            .and_then(Value::as_str)
            .filter(|v| !v.is_empty())
    })
    .ok_or("WeGame 未返回角色，请确认该 QQ 已创建 PC 游戏角色")?
    .to_owned())
}

pub async fn candidate(
    client: &Client,
    (cookie, cookies_expire_at): (String, [Option<i64>; 2]),
    mut qq: QqLogin,
) -> Result<Account, Failure> {
    qq.uin = qq.uin.trim_start_matches('0').to_string();
    if qq.uin.is_empty() || !qq.uin.bytes().all(|n| n.is_ascii_digit()) {
        return Err("QQ 身份无效".into());
    }
    qq.check_web(client, &cookie, true, None).await?;
    let data = request(
        None,
        client,
        &cookie,
        Some(&mut qq),
        "GetRoleInfo",
        role_body(),
    )
    .await?;
    let openid = role_openid(&data)?;
    let mut acc = Account {
        pending: None,
        initial_asset: asset_values(&data, &openid).ok(),
        cookie,
        openid,
        area: 36,
        account_type: 1,
        qq: Some(qq),
        cookies_expire_at,
        diagnostics: Diagnostics::default(),
        logged_in_at: Some(crate::now()),
        refreshed_at: None,
        expired_at: None,

        refresh_failed_at: None,
        checked_at: None,
    };
    acc.diagnostics.name = data
        .pointer("/role_info/name")
        .and_then(Value::as_str)
        .map(str::to_owned);
    Ok(acc)
}
impl Account {
    pub fn ids(&self) -> (String, String) {
        (
            crate::hash(&self.qq.as_ref().unwrap().uin),
            crate::hash(&self.openid),
        )
    }
    pub fn identity(&self) -> Value {
        let u = &self.qq.as_ref().unwrap().uin;
        json!({"name":self.diagnostics.name,"masked":format!("••••{}",&u[u.len().saturating_sub(3)..]),"at":self.logged_in_at})
    }
    pub fn status(&self) -> Value {
        json!({"web":self.qq.as_ref().map(QqLogin::web_status),"checked":self.checked_at,"check":self.diagnostics.check,"expired":self.expired_at,"error":self.diagnostics.error,"refreshed":self.refreshed_at,"login":self.logged_in_at,"deadline":self.cookies_expire_at[1],"failures":self.diagnostics.failures,"battle":self.diagnostics.last_battle,"events":self.diagnostics.events})
    }
}
pub struct Session<'a> {
    pub app: &'a App,
    pub auth: Account,
}
impl Session<'_> {
    fn event(&mut self, event: Option<(&str, i64)>) {
        if let Some((k, _)) = event {
            *self.auth.diagnostics.events.entry(k.into()).or_default() += 1;
        }
    }
    pub async fn prepare(&mut self) -> Result<Option<Value>, Failure> {
        match self.auth.prepare(&self.app.client, false).await {
            Err("授权失效") => {
                self.auth.expired_at.get_or_insert_with(crate::now);
                Err(LOGIN_EXPIRED.into())
            }
            other => Ok(other?),
        }
    }

    async fn call(&mut self, request: WeGameRequest<'_>) -> Result<Value, Failure> {
        let at = crate::now();
        if self.auth.usable_core() {
            let (response, mut next) = request
                .send(&self.app.client, &self.auth.cookie, self.auth.qq.clone())
                .await?;
            if let (Some(q), Some(n)) = (self.auth.qq.as_mut(), next.as_ref()) {
                q.web = n.web.clone();
            }
            let update = cookie_updates(&response, &self.auth, at);
            let data = response_json(response).await?;
            if !is_expired(&data) {
                if check_result(&data).is_ok() {
                    if let Some((cookie, deadlines)) = update {
                        if cookie == self.auth.cookie {
                            self.auth.cookies_expire_at = deadlines;
                        } else {
                            // inspect uses stateless requests (no nested ticket adoption).
                            let valid = self.auth.validate_id(&cookie).is_ok()
                                && cookie_value(&cookie, "tgp_ticket").is_some()
                                && Box::pin(self.auth.inspect(
                                    &self.app.client,
                                    &cookie,
                                    next.as_mut(),
                                    None,
                                ))
                                .await
                                .is_ok();
                            if valid {
                                self.auth.cookie = cookie;
                                self.auth.cookies_expire_at = deadlines;
                                self.event(Some(("cookie_rotated", at)));
                            } else {
                                next = self.auth.qq.clone();
                                self.event(Some(("cookie_rejected", at)));
                            }
                        }
                    }
                    self.auth.qq = next;
                    if self.auth.expired_at.is_some() {
                        self.auth.clear_failure();
                    }
                }
                return Ok(data);
            }
            self.event(Some(("remote_expired", at)));
        } else {
            self.event(Some(("local_cookie_unavailable", at)));
        }
        if self.auth.expired_at.is_none() {
            self.auth.expired_at = Some(at);
            self.event(Some(("expired", at)));
        }
        Err(LOGIN_EXPIRED.into())
    }

    async fn battle(&mut self, method: &str, body: Value) -> Result<Value, Failure> {
        let client = &self.app.client;
        request(Some(self), client, "", None, method, body).await
    }

    pub async fn role_assets(&mut self) -> Result<Option<Value>, Failure> {
        let d = self.battle("GetRoleInfo", role_body()).await?;
        if role_openid(&d)? != self.auth.openid {
            return Err("角色不一致".into());
        }
        Ok(asset_values(&d, &self.auth.openid).ok())
    }

    pub async fn assets(&mut self) -> Result<Value, Failure> {
        self.role_assets()
            .await?
            .ok_or_else(|| "资产字段缺失".into())
    }
}
fn asset_values(d: &Value, openid: &str) -> Result<Value, Failure> {
    if role_openid(d)? != openid {
        return Err("角色不一致".into());
    }
    let n = |k: &str| {
        d["role_info"][k]
            .as_i64()
            .or_else(|| d["role_info"][k].as_str()?.parse::<i64>().ok())
            .filter(|v| *v >= 0)
            .ok_or("资产字段缺失")
    };
    Ok(
        json!({"at":crate::now(),"total":n("totalPrice")?,"balance":n("hafcoinnum")?,"level":d["role_info"]["level"]}),
    )
}
impl Session<'_> {
    pub fn take_initial_asset(&mut self) -> Option<Value> {
        self.auth
            .initial_asset
            .take()
            .filter(|a| (0..300).contains(&(crate::now() - crate::num(a, "at"))))
    }
    pub fn resuming(&self, cutoff: i64, latest_room: Option<&str>) -> bool {
        self.auth.pending.as_ref().is_some_and(|p| {
            p.cutoff == cutoff
                && p.latest_room.as_deref() == latest_room
                && (0..600).contains(&(crate::now() - p.at))
        })
    }
    pub async fn games(
        &mut self,
        cutoff: i64,
        latest_room: Option<&str>,
    ) -> Result<Vec<Match>, Failure> {
        if self.auth.openid.trim().is_empty() {
            return Err("战绩角色缺失".into());
        }
        let resume = self.resuming(cutoff, latest_room);
        let mut batch = self
            .auth
            .pending
            .take()
            .filter(|_| resume)
            .unwrap_or_else(|| PendingPage {
                cutoff,
                latest_room: latest_room.map(str::to_owned),
                at: crate::now(),
                rows: Vec::new(),
                cursor: None,
                seen: HashSet::new(),
            });
        loop {
            if batch.seen.len() >= MAX_PAGES {
                return Err("WeGame 已达到单次 50 页上限，未提交不完整批次".into());
            }
            let body = battle_body(
                &self.auth.openid,
                self.auth.area,
                self.auth.account_type,
                batch.cursor.as_deref(),
            );
            let payload = match self.battle("GetBattleList", body).await {
                Ok(data) => data,
                Err(e) => {
                    if e.to_string().contains("安全验证") {
                        batch.at = crate::now();
                        self.auth.pending = Some(batch);
                    }
                    return Err(e);
                }
            };
            let (rows, next) = page_until(&payload, latest_room)?;
            let reached = rows
                .last()
                .is_some_and(|r| r.match_time.timestamp() < cutoff);
            if !rows.windows(2).all(|w| w[0].match_time >= w[1].match_time)
                || batch
                    .rows
                    .last()
                    .zip(rows.first())
                    .is_some_and(|(a, b)| a.match_time < b.match_time)
            {
                return Err("WeGame 战绩时间顺序异常，未提交批次".into());
            }
            batch.rows.extend(rows);
            let Some(cursor) = next.filter(|_| !reached) else {
                break;
            };
            if !batch.seen.insert(cursor.clone()) {
                return Err("WeGame 分页游标重复，未提交这一批战绩".into());
            }
            batch.cursor = Some(cursor);
            if batch.seen.len() < MAX_PAGES {
                tokio::time::sleep(next_page_delay()).await;
            }
        }
        self.auth.diagnostics.last_battle = Some(crate::now());
        Ok(batch.rows)
    }
    pub async fn verify(&mut self, ticket: String, randstr: String) -> Result<(), Failure> {
        let data = self
            .call(WeGameRequest::Verify(&Verification { ticket, randstr }))
            .await?;
        check_result(&data)
    }
}
struct Verification {
    ticket: String,
    randstr: String,
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn incremental_boundary_is_a_room_not_a_timestamp() {
        let row = |id: Value| {
            json!({
                "mapId":2202, "dtEventTime":"2026-12-15 12:00:08",
                "roomId":id,"gameResult":0,"ProfitLoss":"123"
            })
        };
        let payload = json!({"sols":[
            row(json!("new")), row(json!("18446744073709551610")), row(json!("same-time")),
            {"dtEventTime":"2026-12-15 12:00:07","roomId":"old"}
        ]});
        let (matches, next) = page_until(&payload, Some("18446744073709551610")).unwrap();
        assert_eq!(matches.len(), 3);
        assert_eq!(matches[2].match_id, "same-time");
        assert!(next.is_none());
        // Without the exact boundary, invalid rows must still fail the batch.
        assert!(page_until(&payload, Some("another-room")).is_err());
    }

    #[test]
    fn web_pagination_filters_before_lookahead() {
        let row = |i: i64| json!({"roomId":i,"dtEventTime":format!("2026-12-15 12:00:{i:02}"),"mapId":2202,"gameResult":0,"ProfitLoss":"123"});
        let mut rows = vec![json!({"mapId":80})];
        rows.extend((1..=7).rev().map(row));
        assert_eq!(page(&json!({"sols":rows})).unwrap().1, None);
        rows.push(json!({"lookahead":true}));
        let (matches, next) = page(&json!({"sols":rows})).unwrap();
        assert_eq!(matches.len(), 7);
        assert_eq!(next.as_deref(), Some("2026-12-15 12:00:01"));
        assert_eq!(matches[6].match_id, "1");
        let mut text = row(9);
        text["mapId"] = json!("80");
        assert_eq!(page(&json!({"sols":[text]})).unwrap().0.len(), 1);
    }
    #[test]
    fn random_inter_page_wait_is_bounded() {
        let values: HashSet<_> = (0..128).map(|_| next_page_delay().as_millis()).collect();
        assert!(values.len() > 1 && values.iter().all(|ms| (500..=1000).contains(ms)));
    }
    #[test]
    fn battle_net_profit_is_required_and_signed() {
        let row = json!({"roomId":"battle","dtEventTime":"2026-12-11 12:00:00","mapId":"2201","gameResult":"0","ProfitLoss":"-12345","FinalPrice":999999,"armedForceId":"10010","killPlayer":0,"killCnt":6,"gameTime":449,"startTime":"1797323357"});
        let decoded = decode(json!({"result":{"error_code":0},"sols":[row.clone()]})).unwrap();
        assert_eq!(
            (decoded[0].agent, decoded[0].kills, decoded[0].seconds),
            (Some(10010), Some(0), Some(449))
        );
        assert_eq!(decoded[0].started, Some(1797323357));
        assert_eq!(decoded[0].net_gain, -12345);
        assert_eq!(decoded[0].match_id, "battle");
        let mut missing = row;
        missing.as_object_mut().unwrap().remove("ProfitLoss");
        assert!(decode(json!({"sols":[missing]})).is_err());
        assert!(decode(json!({"result":{"error_code":1},"sols":[]})).is_err());
        assert!(decode(json!({"sols":[]})).unwrap().is_empty());
    }

    #[test]
    fn reject_wrong_or_unchanged_identity() {
        let a = existing_account();
        assert!(a.validate_id("tgp_id=234; tgp_ticket=new").is_err());
        assert!(a.validate_id(&a.cookie).is_err());
        assert!(a.validate_id("tgp_id=123; tgp_ticket=new").is_ok());
        assert!(
            asset_values(
                &json!({"role_info":{"openid":"other","totalPrice":1,"hafcoinnum":1}}),
                "role"
            )
            .is_err()
        );
    }
    #[test]
    fn login_records_only_explicit_deadlines() {
        let response = Response::from(
            axum::http::Response::builder()
                .header("set-cookie", "tgp_ticket=value; Path=/; Max-Age=600")
                .header("set-cookie", "tgp_id=abc; Path=/")
                .body("")
                .unwrap(),
        );
        let [id, ticket] = login_deadlines(&response);
        assert!(id.is_none());
        assert!(ticket.unwrap() > Utc::now().timestamp());
    }

    fn existing_account() -> Account {
        serde_json::from_value(json!({
            "cookie": "tgp_id=123; tgp_ticket=old",
            "openid": "role",
            "area": 36,
            "account_type": 1
        }))
        .unwrap()
    }

    #[test]
    fn existing_account_has_no_qq_credentials_or_session_times() {
        let account = existing_account();
        assert!(account.qq.is_none());
        assert!(account.logged_in_at.is_none());
        assert!(account.refreshed_at.is_none());
        assert!(account.expired_at.is_none());
    }

    #[test]
    fn only_scoped_wegame_cookies_are_persisted_and_deletions_are_honored() {
        let mut auth = existing_account();
        let response = Response::from(axum::http::Response::builder()
            .header("set-cookie", "tgp_ticket=new==; Domain=.wegame.com.cn; Path=/; Max-Age=600; HttpOnly; Secure")
            .header("set-cookie", "p_skey=ignore; Path=/")
            .header("set-cookie", "tgp_ticket=ignore; Domain=not-wegame.com.cn; Path=/")
            .header("set-cookie", "tgp_ticket=ignore; Path=/api")
            .header("set-cookie", "tgp_ticket=ignore")
            .body("").unwrap());
        (auth.cookie, auth.cookies_expire_at) = cookie_updates(&response, &auth, 1000).unwrap();
        assert_eq!(auth.cookie, "tgp_id=123; tgp_ticket=new==");
        assert_eq!(auth.cookies_expire_at, [None, Some(1600)]);
        let deleted = Response::from(
            axum::http::Response::builder()
                .header("set-cookie", "tgp_ticket=removed; Path=/; Max-Age=0")
                .body("")
                .unwrap(),
        );
        assert_eq!(
            cookie_updates(&deleted, &auth, 1001),
            Some(("tgp_id=123".to_owned(), [None, None]))
        );
        assert!(ticket_cookie("123", "bad; extra=x").is_none());
    }
}
