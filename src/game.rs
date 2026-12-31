mod battles;
#[cfg(test)]
use battles::store;
use battles::{Trigger, sync};
pub(crate) use battles::{refresh_assets, sync_wait_ms, visit_due};
pub mod renewal;
use super::*;
pub struct Flow {
    uid: i64,
    owner: String,
    until: i64,
    name: String,
    recovery: bool,
    attempt: delta::Attempt,
    candidate: Option<wegame::Account>,
}
struct Lock(App, i64);
impl Drop for Lock {
    fn drop(&mut self) {
        self.0.busy.lock().unwrap().remove(&self.1);
    }
}
fn lock(app: &App, id: i64) -> R<Lock> {
    if !app.busy.lock().unwrap().insert(id) {
        return Err(ErrMsg(409, "正在更新，请稍后重试".into()));
    }
    Ok(Lock(app.clone(), id))
}
fn owner(db: &Connection, h: &HeaderMap) -> R<i64> {
    let uid = users::who(db, &cookie(h, "hafu"))?.ok_or_else(deny)?;
    need(
        db.query_row(
            "SELECT closing IS NULL FROM users WHERE uid=?",
            [uid],
            |r| r.get(0),
        )?,
        "已申请注销",
    )?;
    Ok(uid)
}
fn compare(db: &Connection, id: i64, qq: &str, role: &str, recovery: bool) -> R<()> {
    let valid:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM users WHERE uid=?1 AND NOT disabled AND NOT demo AND closing IS NULL AND ((qq=?2 AND role=?3) OR (qq IS NULL AND role IS NULL AND NOT ?4))) AND NOT EXISTS(SELECT 1 FROM users WHERE uid<>?1 AND (qq=?2 OR role=?3))",params![id,qq,role,recovery],|r|r.get(0))?;
    need(valid, "游戏身份不匹配或已绑定其他账号，原绑定未修改")
}
pub async fn action(app: App, op: &str, v: &V, h: &HeaderMap) -> R<V> {
    let db = app.db()?;
    let name = txt(v, "name").trim().to_ascii_lowercase();
    let auth = cookie(h, "hafu");
    if op == "backup" {
        let id = owner(&db, h)?;
        need(
            db.query_row("SELECT admin FROM users WHERE uid=?", [id], |r| r.get(0))?,
            "仅管理员可备份",
        )?;
        throttle(&db, "backup", 2, 60)?;
        let file = format!("backup-{}-{}.sqlite3", now(), &random()[..6]);
        let path = app.path.with_file_name(&file);
        db.execute("VACUUM INTO ?", [path.to_string_lossy().as_ref()])?;
        audit(&db, id, &format!("备份 {file}"))?;
        return Ok(json!({"file":file}));
    }
    if op == "disconnect" {
        let id = owner(&db, h)?;
        let _busy = lock(&app, id)?;
        db.execute(
            "UPDATE users SET game=NULL,verified=0,asset=NULL,stats='{}' WHERE uid=?",
            [id],
        )?;
        audit(&db, id, "退出游戏授权")?;
        return Ok(json!({}));
    }
    need(!app.offline, "本实例处于离线测试模式")?;
    if op == "auth-check" || op == "auth-refresh" {
        let id = owner(&db, h)?;
        throttle(&db, &format!("maintenance{id}"), 1, 60)?;
        drop(db);
        return renewal::run(
            &app,
            id,
            if op == "auth-check" {
                "检查"
            } else {
                "手动换票"
            },
        )
        .await;
    }
    if op == "sync" || op == "verify" {
        let id = users::resolve(&db, &name)?;
        let viewer = users::who(&db, &auth)?.unwrap_or(0);
        let s = users::check_public(&db, id, viewer, h)?;
        if viewer != id && s[op] != true {
            return Err(deny());
        }
        let trigger = if op == "verify" {
            let t = txt(v, "ticket");
            let r = txt(v, "randstr");
            need(
                (1..=4096).contains(&t.len()) && (1..=256).contains(&r.len()),
                "验证结果不完整",
            )?;
            throttle(&db, &format!("verify{id}"), 6, 60)?;
            Trigger::Verify(t.to_owned(), r.to_owned())
        } else if v["visit"] == true {
            Trigger::Visit
        } else {
            Trigger::Manual
        };
        drop(db);
        let result = sync(&app, id, trigger).await?;
        let skipped = result["skipped"] == true;
        let expired = result["expired"].is_number();
        let message = if skipped {
            "无需重复同步"
        } else if result["ok"] == true {
            "同步完成"
        } else if result["required"] == true {
            "等待安全验证"
        } else if expired {
            if viewer == id {
                "游戏授权已过期，请重新扫码"
            } else {
                "游戏授权已过期，请联系账本所有者"
            }
        } else if num(&result, "limitedUntil") > now() {
            "腾讯请求受限，请稍后重试"
        } else {
            "战绩暂时无法更新，请稍后重试"
        };
        return Ok(json!({
            "skipped":skipped,
            "syncWaitMs":sync_wait_ms(&app.db()?, id)?,
            "required":result["required"]==true && (viewer==id || s["verify"]==true),
            "added":if viewer==id || s["games"]==true {result["added"].clone()} else {V::Null},
            "ok":result["ok"],
            "expired":expired,
            "message":message
        }));
    }
    let sid = txt(v, "sessionId").to_owned();
    if op == "qr" {
        let recovery = v["recovery"] == true;
        let uid = if recovery {
            users::consume(&db, txt(v, "challenge"), "captcha", txt(v, "answer"))?;
            let id = users::resolve(&db, &name)?;
            need(
                db.query_row("SELECT qq IS NOT NULL FROM users WHERE uid=?", [id], |r| {
                    r.get(0)
                })?,
                "该账号尚未绑定游戏，请使用密保找回",
            )?;
            id
        } else {
            owner(&db, h)?
        };
        throttle(&db, &format!("qr{uid}"), 6, 300)?;
        drop(db);
        let _permit = app.net.acquire().await.unwrap();
        let (attempt, image) = delta::start().await?;
        let mut flows = app.qr.lock().await;
        flows.retain(|_, f| f.until > now() && (f.uid != uid || f.recovery != recovery));
        flows.insert(
            txt(&image, "sessionId").into(),
            Flow {
                uid,
                owner: auth,
                until: now() + 300,
                name,
                recovery,
                attempt,
                candidate: None,
            },
        );
        return Ok(image);
    }
    let mut flow = app
        .qr
        .lock()
        .await
        .remove(&sid)
        .ok_or_else(|| err("二维码会话已失效"))?;
    need(flow.until > now() && flow.owner == auth, "会话已失效")?;
    let id = flow.uid;
    if !flow.recovery {
        need(owner(&db, h)? == id, "用户已变更")?;
    }
    if op == "cancel" {
        return Ok(json!({}));
    }
    if op == "poll" && flow.candidate.is_none() {
        let _permit = app.net.acquire().await.unwrap();
        flow.candidate = delta::poll(&mut flow.attempt).await?;
        if flow.candidate.is_none() {
            app.qr.lock().await.insert(sid, flow);
            return Ok(json!({"waiting":true}));
        }
    }
    let a = flow.candidate.as_ref().ok_or_else(deny)?;
    let (qq, role) = a.ids();
    compare(&db, id, &qq, &role, flow.recovery)?;
    if flow.recovery {
        audit(&db, id, "QQ 找回身份已验证")?;
        return Ok(json!({"ticket":users::ticket(&db,Some(id),"qq",&flow.name)?}));
    }
    if op == "poll" {
        let identity = a.identity();
        app.qr.lock().await.insert(sid, flow);
        return Ok(json!({"identity":identity}));
    }
    let _lock = lock(&app, id)?;
    let first = dt(v, "first")?;
    need(first <= now() && first >= 1609459200, "战绩范围无效")?;
    let tx = db.unchecked_transaction()?;
    need(owner(&tx, h)? == id, "登录状态已失效")?;
    compare(&tx, id, &qq, &role, false)?;
    tx.execute("UPDATE users SET first_day=CASE WHEN qq IS NULL THEN ?1 ELSE first_day END,qq=?2,role=?3,identity=?4,game=?5,asset=NULL,verified=0,stats=?6,last_sync=0,last_ok=0 WHERE uid=?7",params![first,qq,role,a.identity().to_string(),serde_json::to_string(a).unwrap(),a.status().to_string(),id])?;
    tx.execute("DELETE FROM renewal_state WHERE uid=?", [id])?;
    audit(&tx, id, "确认游戏授权")?;
    tx.commit()?;
    drop(_lock);
    let bg = app.clone();
    tokio::spawn(crate::request_log::task("authorized", async move {
        let _ = sync(&bg, id, Trigger::Authorized).await;
    }));
    Ok(json!({}))
}
pub async fn worker(app: App) {
    loop {
        if let Err(e) = tick(&app) {
            eprintln!("队列异常 {}", e.1)
        }
        app.qr.lock().await.retain(|_, f| f.until > now());
        tokio::time::sleep(Duration::from_secs(12)).await;
    }
}
fn tick(app: &App) -> R<()> {
    let db = app.db()?;
    db.execute_batch("DELETE FROM limits WHERE until<=unixepoch(); DELETE FROM tickets WHERE expires<=unixepoch(); DELETE FROM sessions WHERE expires<=unixepoch(); DELETE FROM users WHERE closing<=unixepoch() AND NOT admin;")?;
    if app.offline {
        return Ok(());
    }
    renewal::dispatch(app, &db)?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn cooldown_is_shared_across_names_and_never_extends_on_retry() {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".local/tmp")
            .join(random());
        std::fs::create_dir_all(&folder).unwrap();
        let app = setup(folder.join("test.sqlite3"), false).unwrap();
        let db = app.db().unwrap();
        db.execute_batch("INSERT INTO users(uid,password,security,settings,first_day,game,last_sync,last_ok) VALUES(2,'','{}','{}',0,'{}',unixepoch()-8,unixepoch()-8);
            INSERT INTO names VALUES('primary',2,0),('alias',2,1);").unwrap();
        let mut settings = users::default_settings("test");
        settings["visibility"] = json!("public");
        db.execute(
            "UPDATE users SET settings=? WHERE uid=2",
            [settings.to_string()],
        )
        .unwrap();
        let h = HeaderMap::new();
        let alias = json!({"name":"alias","entry":true});
        let view = |viewer, request: &V| ledger::view(&db, viewer, request, &h).unwrap();
        assert!(view(0, &alias).get("syncWaitMs").is_none());
        settings["sync"] = json!(true);
        db.execute(
            "UPDATE users SET settings=? WHERE uid=2",
            [settings.to_string()],
        )
        .unwrap();
        let owner = view(2, &json!({"name":"primary","manage":true}));
        let guest = view(0, &alias);
        assert!(num(&owner, "syncWaitMs") <= 52_000);
        assert!(num(&guest, "syncWaitMs") <= num(&owner, "syncWaitMs"));
        assert_ne!(guest["autoSync"], true);
        let reply = action(app.clone(), "sync", &alias, &h).await.unwrap();
        assert_eq!(reply["skipped"], true);
        assert_eq!(reply["ok"], true);
        assert!((1..=num(&guest, "syncWaitMs")).contains(&num(&reply, "syncWaitMs")));
        db.execute("UPDATE users SET verified=1 WHERE uid=2", [])
            .unwrap();
        assert_eq!(sync_wait_ms(&db, 2).unwrap(), 0);
        assert_eq!(
            sync(&app, 2, Trigger::Manual).await.unwrap()["required"],
            true
        );
        drop(db);
        drop(app);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn binding_identity_and_correction_isolation() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(include_str!("schema.sql")).unwrap();
        db.execute_batch("INSERT INTO users(uid,password,security,settings,first_day) VALUES(2,'','{}','{}',0),(3,'','{}','{}',0)").unwrap();
        assert!(compare(&db, 2, "q1", "r1", true).is_err());
        assert!(compare(&db, 2, "q1", "r1", false).is_ok());
        db.execute_batch("UPDATE users SET qq='q1',role='r1' WHERE uid=2")
            .unwrap();
        assert!(compare(&db, 2, "q1", "r1", true).is_ok());
        assert!(compare(&db, 2, "q2", "r1", false).is_err());
        assert!(compare(&db, 3, "q1", "r2", false).is_err());
        assert!(compare(&db, 3, "q2", "r1", false).is_err());
        let mut m = wegame::Match {
            match_id: "room".into(),
            match_time: Utc::now(),
            map_name: "2202".into(),
            is_escape: true,
            gain: Some(60),
            net_gain: 35,
            agent: Some(10010),
            kills: Some(0),
            seconds: Some(449),
            started: None,
        };
        for id in [2, 3] {
            assert_eq!(store(&db, id, std::slice::from_ref(&m)).unwrap(), 1);
        }
        db.execute("UPDATE games SET manual=0 WHERE uid=2", [])
            .unwrap();
        m.net_gain = 20;
        m.gain = None;
        m.agent = None;
        m.kills = Some(2);
        assert_eq!(store(&db, 2, &[m]).unwrap(), 0);
        assert_eq!(db.query_row("SELECT count(*) FROM battle_details WHERE agent=10010 AND kills=CASE uid WHEN 2 THEN 2 ELSE 0 END",[],|r|r.get::<_,i64>(0)).unwrap(),2);
        assert_eq!(
            db.query_row(
                "SELECT sum(net),sum(gain),sum(manual) FROM games",
                [],
                |r| Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?
                ))
            )
            .unwrap(),
            (55, 120, 0)
        );
        assert_eq!(
            db.query_row("SELECT uid FROM revisions", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            2
        );
    }
}
