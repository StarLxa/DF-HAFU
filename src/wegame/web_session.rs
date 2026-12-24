use super::*;
use crate::delta::{update_session, web_cookie};

const CHECK: &str = "/api/forum/lua/tgpforum_auth_svr/checklogin";
const BIZ: &str = "tgp_biz_ticket";
const ROLE: &str = "/api/v1/wegame.pallas.dfm.DfmBattle/GetRoleInfo";
const BATTLE: &str = "/api/v1/wegame.pallas.dfm.DfmBattle/GetBattleList";

/// Safe for the owner's dashboard. Never store response text, identities or cookies here.
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct WebCheck {
    at: i64,
    result: String,
    http: Option<u16>,
    code: Option<i32>,
    change: Option<String>,
    init: Option<i64>,
    valid: Option<i64>,
    refresh: Option<i64>,
    sent: Option<bool>,
}

fn digits(value: &Value) -> Option<String> {
    value.as_u64().map(|v| v.to_string()).or_else(|| {
        value
            .as_str()
            .filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
            .map(str::to_owned)
    })
}

impl QqLogin {
    fn has_business(&self) -> bool {
        cookie_value(&web_cookie(Some(self), "", BATTLE), BIZ).is_some()
    }
    pub(super) fn web_status(&self) -> Value {
        let ready = self.has_business();
        json!({"check": self.web, "available": ready, "cookieDeadline": self.session.get(BIZ).and_then(|v|v.1)})
    }
    pub(super) fn battle_sent(&mut self, cookie: &str) {
        self.web.sent = Some(cookie_value(cookie, BIZ).is_some());
    }
    pub(super) fn reset_business(&mut self) {
        self.web = WebCheck::default();
        self.session.remove(BIZ);
        self.paths.remove(BIZ);
    }
    pub(super) async fn check_web(
        &mut self,
        c: &Client,
        core: &str,
        force: bool,
        bound_role: Option<&str>,
    ) -> Result<Option<Value>, &'static str> {
        let now = crate::now();
        if !force && self.web.result == "通过" && (0..300).contains(&(now - self.web.at)) {
            return Ok(None);
        }
        self.web = WebCheck {
            at: now,
            ..Default::default()
        };
        let result = self.fetch_web(c, core, bound_role).await;
        self.web.result = result.as_ref().err().copied().unwrap_or("通过").to_owned();
        // The web SDK and the battle service can disagree. Only the latter can
        // confirm that a usable game session has stopped working.
        match result {
            Err(e @ ("请求受限" | "账号不匹配" | "需要安全验证")) => Err(e),
            Ok(asset) => Ok(asset),
            Err(_) => Ok(None),
        }
    }
    async fn fetch_web(
        &mut self,
        c: &Client,
        core: &str,
        bound_role: Option<&str>,
    ) -> Result<Option<Value>, &'static str> {
        let response = crate::request_log::send(
            c.get(service_url(CHECK))
                .query(&[
                    ("agent_client_type", "1"),
                    ("t", &Utc::now().timestamp_millis().to_string()),
                    ("from_src", "we.game.site"),
                ])
                .header(COOKIE, web_cookie(Some(self), core, CHECK))
                .header("Referer", "https://www.wegame.com.cn/home/")
                .header("Accept", "*/*")
                .header("Content-Type", "application/json")
                .header("Accept-Language", "en-US,en;q=0.9,zh-CN;q=0.8,zh;q=0.7")
                .timeout(Duration::from_secs(5)),
        )
        .await
        .map_err(|_| "连接失败")?;
        self.web.http = Some(response.status().as_u16());
        if response.status().as_u16() == 429 {
            return Err("请求受限");
        }
        if !response.status().is_success() {
            return Err("网页请求失败");
        }
        let mut next = self.clone();
        let explicit = update_session(&mut next, &response, CHECK).map_err(|_| "账号不匹配")?;
        let (data, mut log) = response.json_traced().await.map_err(|_| "网页响应异常")?;
        self.web.code = data["result"]
            .as_i64()
            .and_then(|v| i32::try_from(v).ok())
            .or_else(|| data["result"].as_str()?.parse().ok());
        next.web.code = self.web.code;
        if data
            .pointer("/result/error_code")
            .and_then(digits)
            .as_deref()
            == Some("8000022")
        {
            return Err("需要安全验证");
        }
        if digits(&data["result"]).as_deref() != Some("1") {
            return Err("网页未确认登录");
        }
        let d = &data["data"];
        let id = digits(&d["tgpid"]).ok_or("网页身份缺失")?;
        if Some(id.as_str()) != cookie_value(core, "tgp_id") {
            return Err("账号不匹配");
        }
        let mut asset = None;
        if let Some(raw) = d.get("uin") {
            let qq = digits(raw).ok_or("网页身份缺失")?;
            if qq.trim_start_matches('0') != self.uin.trim_start_matches('0') {
                return Err("账号不匹配");
            }
        } else {
            // checklogin may omit uin on an existing session. Only try the
            // replacement business cookie, never unrelated changes from this
            // response. Keep the original session until its bound role matches.
            let role = bound_role.filter(|v| !v.is_empty()).ok_or("网页身份缺失")?;
            if !explicit.iter().any(|k| k == BIZ)
                || !self.has_business()
                || !next.has_business()
                || cookie_value(&web_cookie(Some(&next), "", ROLE), BIZ).is_none()
            {
                return Err("网页身份缺失");
            }
            let mut candidate = self.clone();
            candidate
                .session
                .insert(BIZ.into(), next.session[BIZ].clone());
            candidate.paths.insert(BIZ.into(), next.paths[BIZ].clone());
            candidate.web.code = self.web.code;
            log.role_check();
            let info = request(
                None,
                c,
                core,
                Some(&mut candidate),
                "GetRoleInfo",
                role_body(),
            )
            .await
            .map_err(maintenance::diagnostic)?;
            if role_openid(&info).ok().as_deref() != Some(role) {
                return Err("账号不匹配");
            }
            asset = Some(asset_values(&info, role).map_err(|_| "角色或资产校验失败")?);
            if !candidate.has_business() {
                return Err("业务票不可用");
            }
            next = candidate;
        }
        let timing = |k: &str| digits(&d[k])?.parse::<i64>().ok().filter(|n| *n > 0);
        next.web.init = timing("biz_init_time").filter(|v| *v < 253402300800);
        next.web.valid = timing("biz_valid_time");
        next.web.refresh = timing("biz_refresh_time");
        next.web.change = Some(
            if !explicit.iter().any(|k| k == BIZ) {
                "未下发"
            } else {
                match (self.session.get(BIZ), next.session.get(BIZ)) {
                    (_, None) => "已清除",
                    (None, Some(_)) => "已签发",
                    (Some((v, _)), Some((w, _))) if v != w => "已更换",
                    (Some((_, a)), Some((_, b))) if a != b => "有效期变化",
                    _ => "重复下发",
                }
            }
            .into(),
        );
        *self = next;
        log.applied(self.web.change.as_deref());
        Ok(asset)
    }
}

impl Account {
    pub(super) fn usable_core(&self) -> bool {
        COOKIE_NAMES
            .iter()
            .zip(self.cookies_expire_at)
            .all(|(name, expires)| {
                cookie_value(&self.cookie, name).is_some()
                    && expires.is_none_or(|at| at > crate::now())
            })
    }
    pub(crate) async fn prepare(
        &mut self,
        c: &Client,
        force: bool,
    ) -> Result<Option<Value>, &'static str> {
        if !self.usable_core() {
            return Err("授权失效");
        }
        if let Some(qq) = self.qq.as_mut() {
            return qq
                .check_web(c, &self.cookie, force, Some(&self.openid))
                .await;
        }
        Ok(None)
    }
}
