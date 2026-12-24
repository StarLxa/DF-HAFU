use super::*;
#[derive(Clone, Copy, PartialEq)]
pub enum Maintenance {
    Auto,
    Check,
    Force,
}

// Never expose response bodies or ticket material in maintenance reports.
pub struct Report {
    pub ok: bool,
    pub challenge: bool,
    pub exchanged: bool,
    pub reason: String,
    pub asset: Option<Value>,
}
pub(super) fn diagnostic(e: Failure) -> &'static str {
    let msg = e.to_string();
    if msg == "请求受限" {
        "请求受限"
    } else if msg.contains("安全验证") {
        "需要安全验证"
    } else if msg == LOGIN_EXPIRED {
        "授权失效"
    } else {
        "业务查询异常"
    }
}
impl Account {
    async fn inspect_current(&mut self, c: &Client) -> Result<Value, &'static str> {
        let verified_asset = self.prepare(c, true).await?;
        let mut next = self.qq.clone();
        let result = self
            .inspect(c, &self.cookie, next.as_mut(), verified_asset)
            .await;
        if result.is_ok() {
            self.qq = next;
        } else if let (Some(q), Some(n)) = (self.qq.as_mut(), next) {
            q.web = n.web;
        }
        result
    }
    pub(super) async fn inspect(
        &self,
        c: &Client,
        cookie: &str,
        mut qq: Option<&mut QqLogin>,
        verified_asset: Option<Value>,
    ) -> Result<Value, &'static str> {
        let asset = if let Some(snapshot) = verified_asset {
            snapshot
        } else {
            let role = request(
                None,
                c,
                cookie,
                qq.as_deref_mut(),
                "GetRoleInfo",
                role_body(),
            )
            .await
            .map_err(diagnostic)?;
            asset_values(&role, &self.openid).map_err(|_| "角色或资产校验失败")?
        };
        let d = request(
            None,
            c,
            cookie,
            qq,
            "GetBattleList",
            battle_body(&self.openid, self.area, self.account_type, None),
        )
        .await
        .map_err(diagnostic)?;
        page(&d).map_err(|_| "战绩解析失败")?;
        Ok(asset)
    }
    pub(super) fn validate_id(&self, candidate: &str) -> Result<(), &'static str> {
        if cookie_value(candidate, "tgp_id") != cookie_value(&self.cookie, "tgp_id")
            || cookie_value(candidate, "tgp_id").is_none()
        {
            return Err("账号不匹配");
        }
        if cookie_value(candidate, "tgp_ticket") == cookie_value(&self.cookie, "tgp_ticket") {
            return Err("未签发新票据");
        }
        Ok(())
    }
    async fn exchange(&mut self, c: &Client) -> Result<Value, String> {
        let mut qq = self.qq.clone().ok_or("缺少扫码授权")?;
        let active = self.expired_at.is_none()
            && self
                .cookies_expire_at
                .iter()
                .flatten()
                .all(|t| *t > crate::now());
        if !active {
            qq.reset_business();
        }
        let (cookie, deadlines) =
            crate::delta::exchange_wegame(c, &mut qq, if active { &self.cookie } else { "" })
                .await
                .map_err(|(_, axum::Json(v))| {
                    let msg = v["error"].as_str().unwrap_or("换票请求失败");
                    if msg.contains("HTTP 429") {
                        "请求受限 · HTTP 429".to_owned()
                    } else {
                        msg.to_owned()
                    }
                })?;
        self.validate_id(&cookie)?;
        qq.check_web(c, &cookie, true, None).await?;
        let asset = self.inspect(c, &cookie, Some(&mut qq), None).await?;
        self.qq = Some(qq);
        self.cookie = cookie;
        self.cookies_expire_at = deadlines;
        self.refreshed_at = Some(crate::now());
        Ok(asset)
    }
    pub fn bound_to(&self, qq: &str, role: &str) -> bool {
        self.qq.as_ref().is_some_and(|q| crate::hash(&q.uin) == qq)
            && crate::hash(&self.openid) == role
    }
    pub async fn maintain(&mut self, c: &Client, mode: Maintenance) -> Report {
        let mut rotate = mode == Maintenance::Force;
        let result = if rotate {
            self.exchange(c).await
        } else {
            match self.inspect_current(c).await {
                Err("授权失效") => {
                    self.expired_at.get_or_insert_with(crate::now);
                    if mode == Maintenance::Auto {
                        rotate = true;
                        self.exchange(c).await
                    } else {
                        Err("授权失效".to_string())
                    }
                }
                other => other.map_err(String::from),
            }
        };
        let at = crate::now();
        let mut report = Report {
            ok: result.is_ok(),
            exchanged: rotate,
            challenge: false,
            reason: String::new(),
            asset: None,
        };
        if rotate {
            let event = if report.ok {
                "exchange_ok"
            } else {
                "exchange_failed"
            };
            *self.diagnostics.events.entry(event.into()).or_default() += 1;
        }
        match result {
            Ok(asset) => {
                self.clear_failure();
                report.asset = Some(asset);
                report.reason = if rotate {
                    "换票成功，角色和战绩已核对"
                } else {
                    "已复用原授权，角色和战绩已核对"
                }
                .into();
            }
            Err(reason) => {
                report.reason = reason.clone();
                report.challenge = reason == "需要安全验证";
                if !rotate && reason == "授权失效" {
                    self.expired_at = Some(at);
                }
                if rotate {
                    self.diagnostics.failures = self.diagnostics.failures.saturating_add(1);
                    self.refresh_failed_at = Some(at);
                    self.diagnostics.error = Some(reason.clone());
                    if mode == Maintenance::Force
                        && !report.challenge
                        && !reason.contains("请求受限")
                    {
                        match self.inspect_current(c).await {
                            Ok(asset) => {
                                self.expired_at = None;
                                report.asset = Some(asset);
                                report.reason.push_str("，原授权仍有效");
                            }
                            Err(e) => {
                                report.reason.push_str(&format!("，旧票检查：{e}"));
                                report.challenge = e == "需要安全验证";
                                if e == "授权失效" {
                                    self.expired_at = Some(at);
                                }
                            }
                        }
                    }
                }
            }
        }
        self.checked_at = Some(crate::now());
        self.diagnostics.check = Some(report.reason.clone());
        report
    }
}
