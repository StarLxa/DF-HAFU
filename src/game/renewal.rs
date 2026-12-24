use super::*;

pub fn dispatch(app: &App, db: &Connection) -> R<()> {
    let mut st = db.prepare(
        "SELECT uid FROM renewal_queue WHERE scheduled<=unixepoch() ORDER BY scheduled LIMIT 12",
    )?;
    for row in st.query_map([], |r| r.get::<_, i64>(0))? {
        let id = row?;
        let bg = app.clone();
        tokio::spawn(crate::request_log::task("maintenance", async move {
            if let Err(e) = run(&bg, id, "自动维护").await
                && e.0 != 409
            {
                eprintln!("授权维护 UID {id} 失败 {}", e.0);
            }
        }));
    }
    Ok(())
}
pub async fn run(app: &App, id: i64, kind: &str) -> R<V> {
    let _busy = lock(app, id)?;
    let _permit = app.net.acquire().await.unwrap();
    let db = app.db()?;
    let (raw,mut stats,qq,role,failures,due):(String,V,String,String,i64,bool)=db.query_row(
        "SELECT game,stats,qq,role,failures,coalesce(scheduled<=unixepoch(),0) FROM users JOIN renewal_queue USING(uid) WHERE uid=? AND NOT disabled AND NOT verified AND closing IS NULL",
        [id],|r|Ok((r.get(0)?,parse(r.get(1)?),r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?))).optional()?.ok_or_else(||err("请先连接账号或完成安全验证"))?;
    if kind == "自动维护" && !due {
        return Ok(json!({}));
    }
    if num(&stats, "limitedUntil") > now() {
        return Err(ErrMsg(429, "腾讯请求受限，稍后自动重试".into()));
    }
    let mut account: wegame::Account =
        serde_json::from_str(&raw).map_err(|_| err("授权记录异常"))?;
    need(account.bound_to(&qq, &role), "账号绑定不匹配")?;
    let mode = match kind {
        "自动维护" => wegame::Maintenance::Auto,
        "手动换票" => wegame::Maintenance::Force,
        _ => wegame::Maintenance::Check,
    };
    let started = now();
    let report = account.maintain(&app.client, mode).await;
    let at = now();
    let was_expired = stats["expired"].is_number();
    for (k, v) in account.status().as_object().unwrap() {
        stats[k] = v.clone();
    }
    let expired = stats["expired"].is_number();
    if report.challenge {
        stats["reason"] = json!("等待安全验证");
    } else if expired {
        stats["reason"] = json!("游戏授权过期");
    } else if was_expired {
        stats["reason"] = json!("授权已恢复，等待同步");
    }
    stats["required"] = json!(report.challenge);
    if report.asset.is_some() {
        stats["assetAttempt"] = json!(at);
        stats["assetStatus"] = json!("已更新");
    }
    let tx = db.unchecked_transaction()?;
    need(tx.execute("UPDATE users SET game=?1,stats=?2,verified=?3,asset=coalesce(?4,asset) WHERE uid=?5 AND game=?6 AND qq=?7 AND role=?8 AND NOT disabled AND NOT verified AND closing IS NULL",
        params![serde_json::to_string(&account).unwrap(),stats.to_string(),report.challenge,report.asset.map(|a|a.to_string()),id,raw,qq,role])?==1,"授权已变化")?;
    if report.reason.contains("请求受限") {
        tx.execute(
            "UPDATE users SET stats=json_set(stats,'$.limitedUntil',?1) WHERE uid=?2",
            params![at + 3600, id],
        )?;
        tx.execute(
            "INSERT OR REPLACE INTO renewal_state(uid,attempted,failures,retry) VALUES(?,?,?,?)",
            params![id, at, failures, at + 3600],
        )?;
    } else if mode != wegame::Maintenance::Check {
        let n = if report.ok { 0 } else { failures + 1 };
        schedule(&tx, id, at, n, expired)?;
    } else if report.ok && was_expired {
        tx.execute("DELETE FROM renewal_state WHERE uid=?", [id])?;
    }
    let kind = if mode == wegame::Maintenance::Auto && report.exchanged {
        "失效换票"
    } else {
        kind
    };
    let check = &stats["web"]["check"];
    let mut log = report.reason.clone();
    if num(check, "at") >= started
        && let Some(status) = check["result"].as_str().filter(|v| !v.is_empty())
    {
        log.push_str(&format!(
            " · {}",
            if status == "通过" {
                "网页检查通过"
            } else {
                status
            }
        ));
        if status != "通过" {
            if let Some(http) = check["http"].as_u64() {
                log.push_str(&format!(" HTTP {http}"));
            }
            if let Some(code) = check["code"].as_i64() {
                log.push_str(&format!(" result={code}"));
            }
        }
        if let Some(action) = check["change"].as_str() {
            log.push_str(&format!(" · 业务票{action}"));
        }
        if let Some(sent) = check["sent"].as_bool() {
            log.push_str(if sent {
                " · 战绩已携带"
            } else {
                " · 战绩未携带"
            });
        }
    }
    tx.execute(
        "INSERT INTO renewal_log(uid,at,kind,ok,reason) VALUES(?,?,?,?,?)",
        params![id, at, kind, report.ok, log],
    )?;
    tx.commit()?;
    Ok(json!({"ok":report.ok,"reason":report.reason,"required":report.challenge}))
}
fn schedule(db: &Connection, id: i64, at: i64, n: i64, expired: bool) -> R<()> {
    let retry = match n {
        1 => Some(at + 600),
        2 => Some(at + 1200),
        _ => None,
    };
    db.execute("INSERT OR REPLACE INTO renewal_state(uid,attempted,failures,retry,halted) VALUES(?,?,?,?,?)",params![id,at,n,retry,expired&&n>=3])?;
    Ok(())
}
pub fn summary(db: &Connection, id: i64) -> R<V> {
    let interval: i64 = db.query_row("SELECT minutes FROM renewal_config", [], |r| r.get(0))?;
    let queue = list(
        db,
        "SELECT uid,scheduled,failures,halted FROM renewal_queue WHERE ?1=0 OR uid=?1 ORDER BY scheduled",
        [id],
        |r| {
            Ok(
                json!({"uid":r.get::<_,i64>(0)?,"due":r.get::<_,Option<i64>>(1)?,"failures":r.get::<_,i64>(2)?,"halted":r.get::<_,bool>(3)?}),
            )
        },
    )?;
    let logs = list(
        db,
        "SELECT at,uid,kind,ok,reason FROM renewal_log WHERE ?1=0 OR uid=?1 ORDER BY id DESC LIMIT ?2",
        params![id, if id == 0 { 100 } else { 10 }],
        |r| {
            Ok(json!([
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, bool>(3)?,
                r.get::<_, String>(4)?.replace(" · 网页网页", " · 网页")
            ]))
        },
    )?;
    let counts=db.query_row("SELECT count(*),coalesce(sum(ok),0) FROM renewal_log WHERE (?1=0 OR uid=?1) AND kind!='检查' AND at>=?2",params![id,if id==0{(now()+28800)/86400*86400-28800}else{0}],|r|Ok(json!([r.get::<_,i64>(0)?,r.get::<_,i64>(1)?])))?;
    Ok(json!({"interval":interval,"queue":queue,"logs":logs,"counts":counts}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hourly_queue_restart_and_backoff() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("../schema.sql")).unwrap();
        db.execute_batch(r#"INSERT INTO users(uid,password,security,settings,first_day,game,stats) VALUES(2,'','','{}',0,'{}','{"login":100}'),(3,'','','{}',0,'{}','{"login":200}')"#).unwrap();
        let due = |id: i64| {
            db.query_row(
                "SELECT scheduled FROM renewal_queue WHERE uid=?",
                [id],
                |r| r.get::<_, Option<i64>>(0),
            )
            .unwrap()
        };
        assert_eq!(due(2), Some(3700));
        schedule(&db, 2, 3700, 1, false).unwrap();
        assert_eq!(due(2), Some(4300));
        schedule(&db, 2, 4300, 2, false).unwrap();
        db.execute_batch(include_str!("../schema.sql")).unwrap();
        assert_eq!(due(2), Some(5500));
        assert_eq!(due(3), Some(3800));
        schedule(&db, 2, 5500, 3, false).unwrap();
        assert_eq!(due(2), Some(9100));
        schedule(&db, 2, 5500, 3, true).unwrap();
        assert_eq!(due(2), None);
        schedule(&db, 2, 5900, 0, false).unwrap();
        assert_eq!(due(2), Some(9500));
        db.execute_batch(
            "UPDATE renewal_config SET minutes=30;UPDATE users SET verified=1 WHERE uid=3",
        )
        .unwrap();
        assert_eq!(due(2), Some(7700));
        assert_eq!(due(3), None);
        db.execute_batch("UPDATE users SET disabled=1 WHERE uid=2")
            .unwrap();
        assert_eq!(due(2), None);
    }
}

#[cfg(test)]
#[tokio::test]
async fn validated_rotation_and_rollback() {
    use axum::{Router, routing::post};
    use std::sync::atomic::{AtomicUsize, Ordering};
    static MODE: AtomicUsize = AtomicUsize::new(0);
    static NEWEST: AtomicUsize = AtomicUsize::new(8);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    wegame::TEST_ENDPOINT
        .set(format!("http://{}", listener.local_addr().unwrap()))
        .unwrap();
    static EXCHANGES: AtomicUsize = AtomicUsize::new(0);
    static CHECKS: AtomicUsize = AtomicUsize::new(0);
    static ORDER: std::sync::Mutex<Vec<(&str, std::time::Instant)>> =
        std::sync::Mutex::new(Vec::new());
    fn note(step: &'static str) {
        if MODE.load(Ordering::SeqCst) >= 15 {
            ORDER
                .lock()
                .unwrap()
                .push((step, std::time::Instant::now()));
        }
    }
    let router=Router::new()
    .route("/api/v1/wegame.platform.game.AccessControl/VerifyRecongnition",post(||async{
        note("verify");
        Json(json!({"result":{"error_code":0}}))
    }))
    .route("/api/forum/lua/tgpforum_auth_svr/checklogin",axum::routing::get(|h:HeaderMap, uri:axum::http::Uri|async move{
        note("check");
        CHECKS.fetch_add(1,Ordering::SeqCst);
        let mode=MODE.load(Ordering::SeqCst);
        let query=uri.query().unwrap();
        assert!(query.contains("agent_client_type=1") && query.contains("from_src=we.game.site"));
        assert_eq!(h["referer"],"https://www.wegame.com.cn/home/");
        let cookie=h["cookie"].to_str().unwrap();
        assert!(!cookie.contains("uin=o000456"));
        let mut headers=HeaderMap::new();
        let mut status=StatusCode::OK;
        let mut response=json!({"result":"1","data":{"tgpid":"123","uin":456,"biz_init_time":12345,"biz_valid_time":7200,"biz_refresh_time":"3000"}});
        if mode>=6 {
            headers.insert("set-cookie","tgp_biz_ticket=web-secret; Path=/; Secure; HttpOnly".parse().unwrap());
            if mode>=16 {
                response["data"].as_object_mut().unwrap().remove("uin");
                headers.append("set-cookie","p_skey=unverified; Path=/; Secure".parse().unwrap());
                if mode==18 {response["data"]["tgpid"]=json!("999");}
                if mode==19 {response["data"]["uin"]=json!(null);}
                if mode==20 {response["data"].as_object_mut().unwrap().remove("tgpid");}
                if mode==22 {headers.insert("set-cookie","tgp_biz_ticket=web-secret; Path=/api/v1/wegame.pallas.dfm.DfmBattle/GetBattleList; Secure".parse().unwrap());}
            }
            match mode {
                7 => response["data"]["uin"]=json!(999),
                8 => response["data"]["tgpid"]=json!(888),
                9 => response["result"]=json!(0),
                10 => status=StatusCode::TOO_MANY_REQUESTS,
                11 => status=StatusCode::from_u16(702).unwrap(),
                12 => { headers.insert("set-cookie","tgp_biz_ticket=; Max-Age=0; Path=/".parse().unwrap()); },
                _=>{}
            }
        }
        (status,headers,Json(response))
    }))
    .route("/api/middle/clientapi/auth/login_by_qq",post(|headers:HeaderMap,Json(payload):Json<V>|async move{
        let mode=MODE.load(Ordering::SeqCst);
        EXCHANGES.fetch_add(1,Ordering::SeqCst);
        assert_eq!(payload["login_info"]["uin"],"456");
        assert_eq!(headers["user-agent"],delta::LOGIN_AGENT);
        let sent=headers["cookie"].to_str().unwrap();
        assert_eq!(headers["origin"],"https://www.wegame.com.cn");
        if mode==0{
            assert_eq!(sent,"uin=o000456");
        }else{
            for item in ["p_skey=rotated0","uin=o000456","tgp_ticket=test0","tgp_biz_ticket=biz-role0","tgp_third_openid=456"] {
                assert!(sent.split("; ").any(|p|p==item));
            }
            assert_eq!(payload["login_info"]["sig"],"rotated0");
        }
        let mut set=HeaderMap::new();
        set.append("set-cookie",format!("p_skey=rotated{mode}; Path=/; Secure").parse().unwrap());
        set.append("set-cookie",format!("tgp_biz_ticket=biz{mode}; Path=/; Secure").parse().unwrap());
        (set,Json(json!({"code":0,"data":{"result":0,"user_id":"123","wt":format!("test{mode}"),"third_openid":456,"user_info":{"third_type":0}}})))
    }))
    .route("/api/v1/wegame.pallas.dfm.DfmBattle/GetRoleInfo",post(|h:HeaderMap,Json(body):Json<V>|async move{
        note("role");
        assert_eq!(body,json!({"from_src":"df_web","account_type":1,"area":36}));
        assert_eq!(h["referer"],"https://www.wegame.com.cn/helper/df/score-detail/?");
        assert_eq!(h["trpc-caller"],"wegame.pallas.web.DfmBattle");
        assert_eq!(h["accept"],"*/*");
        assert!(h.contains_key("accept-language"));
        let cookie=h["cookie"].to_str().unwrap();
        let wrong=cookie.contains("test1");
        let mut headers=HeaderMap::new();
        let mode=MODE.load(Ordering::SeqCst);
        if mode==0 && cookie.contains("initial") {
            return (headers,Json(json!({"result":{"error_code":8025004}})));
        }
        if matches!(mode,6|16|17) { assert!(cookie.contains("tgp_biz_ticket=web-secret")); }
        if mode>=16 { assert!(!cookie.contains("unverified")); }
        if mode==21 && cookie.contains("tgp_biz_ticket=web-secret") {
            return (headers,Json(json!({"result":{"error_code":8025004}})));
        }
        let wrong = wrong || mode==17;
        if cookie.contains("initial") && (mode==4 || mode==5) {
            let ticket=if MODE.load(Ordering::SeqCst)==4{"test2"}else{"valid"};
            headers.insert("set-cookie",format!("tgp_ticket={ticket}; Path=/; Secure").parse().unwrap());
        }
        if cookie.contains("tgp_ticket=test0") && MODE.load(Ordering::SeqCst)==0{
            for item in ["tgp_biz_ticket=biz0","tgp_env=online","tgp_user_type=0","tgp_third_openid=456","p_skey=rotated0"] {
                assert!(cookie.split("; ").any(|p|p==item));
            }
            headers.append("set-cookie","tgp_biz_ticket=biz-role0; Path=/; Secure".parse().unwrap());
        }
        (headers,Json(json!({"role_info":{"openid":if wrong{"other"}else{"role"},"totalPrice":100,"hafcoinnum":45}})))
    }))
    .route("/api/v1/wegame.pallas.dfm.DfmBattle/GetBattleList",post(|h:HeaderMap,Json(body):Json<V>|async move{
        assert_eq!(body,json!({"from_src":"df_web","size":5,"openid":"role","area":36,"queue":"sol","after":body["after"],"account_type":1,"filters":[]}));
        if MODE.load(Ordering::SeqCst)==15 {
            let row=|n:u32|json!({"mapId":2202,"dtEventTime":format!("2026-12-15 12:00:{n:02}"),"roomId":n,"gameResult":0,"ProfitLoss":100});
            let newest=NEWEST.load(Ordering::SeqCst) as u32;
            if body["after"].is_null(){
                note("first");
                return Json(json!({"sols":(newest-7..=newest).rev().map(row).collect::<Vec<_>>() }));
            }
            assert_eq!(body["after"],row(newest-6)["dtEventTime"]);
            note("second");
            if !ORDER.lock().unwrap().iter().any(|v|v.0=="verify"){
                return Json(json!({"result":{"error_code":8000022}}));
            }
            return Json(json!({"sols":(1..=newest-7).rev().take(8).map(row).collect::<Vec<_>>() }));
        }
        if MODE.load(Ordering::SeqCst)==0 {
            assert!(h["cookie"].to_str().unwrap().contains("tgp_biz_ticket=biz-role0"));
        }
        let mode=MODE.load(Ordering::SeqCst);
        if mode>=16 {note("list");}
        if matches!(mode,6|16) { assert!(h["cookie"].to_str().unwrap().contains("tgp_biz_ticket=web-secret")); }
        if (19..=22).contains(&mode) {assert!(h["cookie"].to_str().unwrap().contains("tgp_biz_ticket=previous"));}
        if mode==13 {return Json(json!({"result":{"error_code":8000022}}));}
        if mode==14 {return Json(json!({"bad":"unexpected"}));}
        Json(match h["cookie"].to_str().unwrap(){
            c if c.contains("test2")=>json!({"result":{"error_code":8025004}}),
            c if c.contains("test3")=>json!({"result":{"error_code":8000022}}),
            _=>json!({"sols":[]})
        })
    }));
    let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    let path = std::env::temp_dir().join(format!("hafu-{}.sqlite3", random()));
    let app = setup(path.clone(), true).unwrap();
    let db = app.db().unwrap();
    let game = json!({"cookie":"tgp_id=123; tgp_ticket=initial","openid":"role","area":36,"account_type":1,"qq":{"uin":"456","p_skey":"dummy","session":{"uin":["o000456",null]}},"logged_in_at":1});
    db.execute("INSERT INTO users(uid,password,security,settings,first_day,game,stats,qq,role) VALUES(2,'','','{}',0,?1,?2,?3,?4)",params![game.to_string(),r#"{"login":1}"#,hash("456"),hash("role")]).unwrap();
    let hold = lock(&app, 2).unwrap();
    assert!(run(&app, 2, "自动维护").await.is_err());
    drop(hold);
    assert_eq!(run(&app, 2, "自动维护").await.unwrap()["ok"], true);
    assert_eq!(run(&app, 2, "自动维护").await.unwrap(), json!({}));
    for n in [1, 2, 1, 3] {
        MODE.store(n, Ordering::SeqCst);
        let result = run(&app, 2, "手动换票").await.unwrap();
        assert_eq!(result["ok"], false);
        assert_eq!(result["required"], n == 3);
        let (ticket,expired,balance):(String,bool,i64)=db.query_row("SELECT json_extract(game,'$.cookie'),json_extract(stats,'$.expired') IS NOT NULL,json_extract(asset,'$.balance') FROM users WHERE uid=2",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).unwrap();
        assert!(ticket.ends_with("=test0"));
        assert_eq!(
            db.query_row(
                "SELECT json_extract(game,'$.qq.p_skey') FROM users WHERE uid=2",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            "rotated0"
        );
        assert_eq!(
            db.query_row(
                "SELECT json_extract(game,'$.qq.session.tgp_biz_ticket[0]') FROM users WHERE uid=2",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            "biz-role0"
        );
        assert!(!expired);
        assert_eq!(balance, 45);
    }
    let report = summary(&db, 2).unwrap();
    assert_eq!(report["counts"], json!([5, 1]));
    assert!(report["queue"][0]["due"].is_null());
    assert!(!report.to_string().contains("test0"));
    assert!(!report.to_string().contains("biz-role0"));
    assert!(run(&app, 2, "手动换票").await.is_err());
    for (mode, expected) in [(4, "initial"), (5, "valid")] {
        MODE.store(mode, Ordering::SeqCst);
        let mut session = wegame::Session {
            app: &app,
            auth: serde_json::from_value(game.clone()).unwrap(),
        };
        session.assets().await.unwrap();
        assert_eq!(
            serde_json::to_value(session.auth).unwrap()["cookie"],
            format!("tgp_id=123; tgp_ticket={expected}")
        );
    }
    // A healthy session is checked and reused even if the web check is inconclusive.
    let mut auth: wegame::Account = serde_json::from_value(game.clone()).unwrap();
    MODE.store(6, Ordering::SeqCst);
    let healthy = auth.maintain(&app.client, wegame::Maintenance::Auto).await;
    assert!(healthy.ok && !healthy.exchanged);
    let status = auth.status();
    assert_eq!(status["web"]["check"]["sent"], true);
    assert_eq!(status["web"]["check"]["change"], "已签发");
    assert_eq!(status["web"]["check"]["refresh"], 3000);
    assert!(status["refreshed"].is_null());
    assert!(!status.to_string().contains("web-secret"));
    let checks = CHECKS.load(Ordering::SeqCst);
    auth.prepare(&app.client, false).await.unwrap();
    assert_eq!(CHECKS.load(Ordering::SeqCst), checks);
    MODE.store(12, Ordering::SeqCst);
    assert!(
        auth.maintain(&app.client, wegame::Maintenance::Auto)
            .await
            .ok
    );
    assert_eq!(auth.status()["web"]["check"]["change"], "已清除");
    assert_eq!(auth.status()["web"]["check"]["sent"], false);
    for mode in [7, 8, 9, 10, 11, 13, 14] {
        MODE.store(mode, Ordering::SeqCst);
        let mut auth: wegame::Account = serde_json::from_value(game.clone()).unwrap();
        let report = auth.maintain(&app.client, wegame::Maintenance::Auto).await;
        assert_eq!(report.ok, matches!(mode, 9 | 11), "mode {mode}");
        assert_eq!(report.challenge, mode == 13);
        assert!(!report.exchanged);
        assert!(auth.status()["expired"].is_null());
        if mode <= 11 {
            assert_eq!(auth.status()["web"]["available"], false);
        }
    }
    // Verify that sync and maintenance share a scoped session across DB reads.
    MODE.store(6, Ordering::SeqCst);
    db.execute(
        "UPDATE users SET verified=0, game=?,stats='{}' WHERE uid=2",
        [game.to_string()],
    )
    .unwrap();
    let sync_result = super::sync(&app, 2, Trigger::Visit).await.unwrap();
    assert_eq!(
        super::sync(&app, 2, Trigger::Visit).await.unwrap()["skipped"],
        true
    );
    assert_eq!(sync_result["ok"], true);
    assert_eq!(sync_result["web"]["check"]["sent"], true);
    assert_eq!(sync_result["web"]["check"]["code"], 1);
    assert_eq!(sync_result["web"]["check"]["http"], 200);
    assert!(!sync_result.to_string().contains("web-secret"));
    db.execute("DELETE FROM renewal_state WHERE uid=2", [])
        .unwrap();
    db.execute(
        "UPDATE users SET stats=json_set(stats,'$.login',1) WHERE uid=2",
        [],
    )
    .unwrap();
    assert_eq!(run(&app, 2, "自动维护").await.unwrap()["ok"], true);
    let after = summary(&db, 2).unwrap();
    assert_eq!(after["logs"][0][2], "自动维护");
    assert!(after["logs"][0][4].as_str().unwrap().contains("重复下发"));
    assert!(!after.to_string().contains("web-secret"));
    assert_eq!(EXCHANGES.load(Ordering::SeqCst), 5);
    MODE.store(15, Ordering::SeqCst);
    db.execute(
        "UPDATE users SET game=?,stats='{}' WHERE uid=2",
        [game.to_string()],
    )
    .unwrap();
    let interrupted = super::sync(&app, 2, Trigger::Authorized).await.unwrap();
    assert_eq!(interrupted["required"], true);
    assert_eq!(interrupted["added"], 0);
    let completed = super::sync(&app, 2, Trigger::Verify("token".into(), "nonce".into()))
        .await
        .unwrap();
    assert_eq!(completed["added"], 8);
    assert_eq!(completed["required"], false);
    let order = ORDER.lock().unwrap().clone();
    assert_eq!(
        order.iter().map(|v| v.0).collect::<Vec<_>>(),
        ["check", "role", "first", "second", "verify", "second"]
    );
    assert!(order[3].1.duration_since(order[2].1).as_millis() >= 500);
    eprintln!(
        "mock page gap {} ms",
        order[3].1.duration_since(order[2].1).as_millis()
    );
    // Extending the range must allow an older game to be recovered even when
    // the first room on page one is already known. Clear the request on commit.
    db.execute_batch(
        "UPDATE users SET first_day=1609545600 WHERE uid=2;
         DELETE FROM games WHERE uid=2 AND room='1';",
    )
    .unwrap();
    ledger::change(&db, 2, "range", &json!({"first":"2021-01-01T12:00"})).unwrap();
    ORDER.lock().unwrap().clear();
    let backfill = super::sync(&app, 2, Trigger::Authorized).await.unwrap();
    assert_eq!(backfill["required"], true);
    let backfill = super::sync(&app, 2, Trigger::Verify("token".into(), "nonce".into()))
        .await
        .unwrap();
    assert_eq!(backfill["added"], 1);

    // A full response is not sufficient reason to request another page.
    for (newest, added) in [(8, 0), (11, 3), (18, 7)] {
        NEWEST.store(newest, Ordering::SeqCst);
        ORDER.lock().unwrap().clear();
        let update = super::sync(&app, 2, Trigger::Authorized).await.unwrap();
        assert_eq!(update["ok"], true);
        assert_eq!(update["added"], added);
        let requests = ORDER.lock().unwrap();
        assert_eq!(requests.iter().filter(|s| s.0 == "first").count(), 1);
        assert!(!requests.iter().any(|s| s.0 == "second"));
    }
    // Nine new games: resume page two after verification, then stop at 18
    // even though that page also has a lookahead.
    NEWEST.store(27, Ordering::SeqCst);
    ORDER.lock().unwrap().clear();
    let interrupted = super::sync(&app, 2, Trigger::Authorized).await.unwrap();
    assert_eq!(interrupted["required"], true);
    assert_eq!(interrupted["added"], 0);
    let completed = super::sync(&app, 2, Trigger::Verify("token".into(), "nonce".into()))
        .await
        .unwrap();
    assert_eq!(completed["added"], 9);
    assert_eq!(
        ORDER
            .lock()
            .unwrap()
            .iter()
            .map(|s| s.0)
            .filter(|x| matches!(*x, "first" | "second" | "verify"))
            .collect::<Vec<_>>(),
        ["first", "second", "verify", "second"]
    );
    NEWEST.store(8, Ordering::SeqCst);
    ORDER.lock().unwrap().clear();
    let auth = wegame::candidate(
        &app.client,
        ("tgp_id=123; tgp_ticket=initial".into(), [None, None]),
        serde_json::from_value(game["qq"].clone()).unwrap(),
    )
    .await
    .unwrap();
    db.execute(
        "UPDATE users SET game=?,stats='{}',first_day=? WHERE uid=2",
        params![
            serde_json::to_string(&auth).unwrap(),
            wegame::parse_time("2026-12-15 12:00:04")
                .unwrap()
                .timestamp()
        ],
    )
    .unwrap();
    let first = super::sync(&app, 2, Trigger::Authorized).await.unwrap();
    assert_eq!(first["ok"], true);
    assert_eq!(
        ORDER
            .lock()
            .unwrap()
            .iter()
            .map(|v| v.0)
            .collect::<Vec<_>>(),
        ["check", "role", "first"]
    );
    // A later checklogin can return a business cookie and tgpid without uin.
    // Exercise both maintenance and sync, including persistence and fallback.
    let mut bound = game.clone();
    bound["qq"]["session"]["tgp_biz_ticket"] = json!(["previous", null]);
    bound["qq"]["paths"] = json!({"tgp_biz_ticket":"/"});
    for mode in [16, 17, 18, 19, 20, 21, 22] {
        MODE.store(mode, Ordering::SeqCst);
        ORDER.lock().unwrap().clear();
        db.execute(
            "UPDATE users SET game=?,stats='{}',verified=0 WHERE uid=2",
            [bound.to_string()],
        )
        .unwrap();
        let report = run(&app, 2, "检查").await.unwrap();
        assert_eq!(report["ok"], !matches!(mode, 17 | 18), "mode {mode}");
        let saved = parse(
            db.query_row("SELECT game FROM users WHERE uid=2", [], |r| r.get(0))
                .unwrap(),
        );
        assert_eq!(
            saved["qq"]["session"]["tgp_biz_ticket"][0],
            if mode == 16 { "web-secret" } else { "previous" },
            "mode {mode}"
        );
        assert_eq!(saved["qq"]["p_skey"], "dummy");
        assert!(saved["expired_at"].is_null());
        let order = ORDER
            .lock()
            .unwrap()
            .iter()
            .map(|v| v.0)
            .collect::<Vec<_>>();
        let expected: &[&str] = match mode {
            17 => &["check", "role"],
            18 => &["check"],
            21 => &["check", "role", "role", "list"],
            _ => &["check", "role", "list"],
        };
        assert_eq!(order, expected, "mode {mode}");
    }
    MODE.store(16, Ordering::SeqCst);
    ORDER.lock().unwrap().clear();
    db.execute(
        "UPDATE users SET game=?,stats='{}' WHERE uid=2",
        [bound.to_string()],
    )
    .unwrap();
    let synced = super::sync(&app, 2, Trigger::Authorized).await.unwrap();
    assert_eq!(synced["ok"], true);
    assert_eq!(synced["web"]["check"]["change"], "已更换");
    assert_eq!(
        ORDER
            .lock()
            .unwrap()
            .iter()
            .map(|v| v.0)
            .collect::<Vec<_>>(),
        ["check", "role", "list"]
    );
    let mut unbound: wegame::Account = serde_json::from_value(game.clone()).unwrap();
    assert!(unbound.prepare(&app.client, true).await.unwrap().is_none());
    assert_eq!(unbound.status()["web"]["available"], false);
    assert_eq!(EXCHANGES.load(Ordering::SeqCst), 5);
    server.abort();
    drop(db);
    std::fs::remove_file(path).unwrap();
}
