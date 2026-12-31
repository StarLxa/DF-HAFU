use super::*;

pub(super) enum Trigger {
    Manual,
    Visit,
    Authorized,
    Verify(String, String),
}

// Keep the client countdown and the final locked check on the same deadline.
// Return a duration so a phone with a different clock never needs server time.
fn wait_ms(last: i64, ok: i64, now_ms: i64) -> i64 {
    ((last + 15).max(ok + 60) * 1000 - now_ms).max(0)
}

pub(crate) fn sync_wait_ms(db: &Connection, id: i64) -> R<i64> {
    Ok(db.query_row(
        "SELECT last_sync,last_ok,verified FROM users WHERE uid=?",
        [id],
        |r| {
            if r.get::<_, bool>(2)? {
                return Ok(0);
            }
            Ok(wait_ms(r.get(0)?, r.get(1)?, Utc::now().timestamp_millis()))
        },
    )?)
}

#[test]
fn sync_wait_boundaries() {
    assert_eq!(wait_ms(100, 100, 100_000), 60_000);
    assert_eq!(wait_ms(100, 100, 159_999), 1);
    assert_eq!(wait_ms(100, 100, 160_000), 0);
    assert_eq!(wait_ms(100, 0, 100_000), 15_000);
    assert_eq!(wait_ms(100, 0, 115_000), 0);
}

// Recheck under the per-account lock. A second tab can hold an outdated view.
pub(crate) fn visit_due(db: &Connection, id: i64) -> R<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM users WHERE uid=? AND NOT demo AND game IS NOT NULL
         AND closing IS NULL AND NOT disabled AND NOT verified
         AND json_extract(stats,'$.expired') IS NULL
         AND coalesce(json_extract(stats,'$.limitedUntil'),0)<=unixepoch()
         AND last_ok < unixepoch()-1800 AND last_sync <= unixepoch()-15)",
        [id],
        |r| r.get(0),
    )?)
}

// Use the time index on raw games, including modes excluded from the ledger.
fn latest_room(db: &Connection, id: i64, first: i64) -> R<Option<String>> {
    Ok(db
        .query_row(
            "SELECT room FROM games WHERE uid=?1 AND at>=?2
         AND NOT EXISTS(SELECT 1 FROM battle_backfill WHERE uid=?1)
         ORDER BY at DESC,room LIMIT 1",
            params![id, first],
            |r| r.get(0),
        )
        .optional()?)
}

#[test]
fn latest_room_uses_raw_games_for_one_account() {
    let db = Connection::open_in_memory().unwrap();
    db.execute_batch(include_str!("../schema.sql")).unwrap();
    db.execute_batch(
        "INSERT INTO users(uid,password,security,settings,first_day)
         VALUES(2,'','','{}',0),(3,'','','{}',0),(4,'','','{}',0);
         INSERT INTO games(uid,room,at,map,escaped,net,manual)
         VALUES(2,'old',10,'2202',1,100,NULL),(2,'ranked',20,'3931',0,0,0),
               (3,'other',30,'2202',1,100,NULL);",
    )
    .unwrap();
    assert_eq!(latest_room(&db, 2, 0).unwrap().as_deref(), Some("ranked"));
    assert_eq!(latest_room(&db, 3, 0).unwrap().as_deref(), Some("other"));
    assert_eq!(latest_room(&db, 4, 0).unwrap(), None);
    assert_eq!(latest_room(&db, 2, 21).unwrap(), None);
}

pub(super) fn store(db: &Connection, id: i64, rows: &[wegame::Match]) -> R<usize> {
    let mut n = 0;
    for r in rows {
        let room = &r.match_id;
        let at = r.match_time.timestamp();
        need(!room.trim().is_empty(), "无效对局编号")?;
        n+=db.execute("INSERT OR IGNORE INTO games(uid,room,at,map,escaped,gain,net)VALUES(?1,?2,?3,?4,?5,?6,?7)",params![id,room,at,r.map_name,r.is_escape,r.gain,r.net_gain])?;
        db.execute(
            "INSERT INTO battle_details(uid,room,agent,kills,seconds,started) VALUES(?1,?2,?3,?4,?5,?6)
            ON CONFLICT(uid,room) DO UPDATE SET agent=coalesce(excluded.agent,agent),
            kills=coalesce(excluded.kills,kills),seconds=coalesce(excluded.seconds,seconds),started=coalesce(excluded.started,started)",
            params![id, room, r.agent, r.kills, r.seconds,r.started],
        )?;
        db.execute("INSERT INTO revisions(uid,room,old) SELECT uid,room,json_array(at,map,escaped,gain,net) FROM games WHERE uid=?1 AND room=?2 AND (at!=?3 OR map!=?4 OR escaped!=?5 OR (gain IS NOT ?6 AND ?6 IS NOT NULL) OR net!=?7)",params![id,room,at,r.map_name,r.is_escape,r.gain,r.net_gain])?;
        db.execute("UPDATE games SET at=?3,map=?4,escaped=?5,gain=coalesce(?6,gain),net=?7 WHERE uid=?1 AND room=?2",params![id,room,at,r.map_name,r.is_escape,r.gain,r.net_gain])?;
    }
    Ok(n)
}
pub(super) async fn sync(app: &App, id: i64, trigger: Trigger) -> R<V> {
    let _lock = lock(app, id)?;
    let _permit = app.net.acquire().await.unwrap();
    let db = app.db()?;
    let (raw,first,last,ok,required,prev):(String,i64,i64,i64,bool,String)=db.query_row("SELECT game,first_day,last_sync,last_ok,verified,stats FROM users WHERE uid=? AND game IS NOT NULL AND NOT disabled AND closing IS NULL",[id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?))).optional()?.ok_or_else(||err("请先扫码授权"))?;
    if matches!(trigger, Trigger::Visit) && !visit_due(&db, id)? {
        return Ok(json!({"skipped":true,"ok":true}));
    }
    let manual = matches!(trigger, Trigger::Manual);
    let verify = if let Trigger::Verify(ticket, nonce) = trigger {
        Some((ticket, nonce))
    } else {
        None
    };
    let old = parse(prev);
    if num(&old, "limitedUntil") > now() {
        return Err(ErrMsg(429, "腾讯请求受限，请稍后重试".into()));
    }
    if verify.is_some() {
        need(required, "当前无需验证")?
    } else if required {
        return Ok(json!({"required":true,"ok":false}));
    } else if manual && wait_ms(last, ok, Utc::now().timestamp_millis()) > 0 {
        // A stale tab may race another sync. Do not call WeGame or extend the timer.
        return Ok(json!({"skipped":true,"ok":true}));
    }
    let latest = latest_room(&db, id, first)?;
    let mut session = wegame::Session {
        app,
        auth: serde_json::from_str(&raw).map_err(|_| err("请重新扫码授权"))?,
    };
    let mut verified_ok = false;
    let mut asset = None;
    let mut asset_status = old["assetStatus"].clone();
    let mut asset_attempt = old["assetAttempt"].clone();
    let result = async {
        let checked = if let Some((t, r)) = verify.clone() {
            session.verify(t, r).await?;
            verified_ok = true;
            None
        } else {
            session.prepare().await?
        };
        // Reuse the role verified during QR confirmation, or retry the exact
        // interrupted list request after an interactive security check.
        if !verified_ok || !session.resuming(first, latest.as_deref()) {
            asset_attempt = json!(now());
            asset_status = json!("更新失败，保留缓存");
            let role = match checked.or(session.take_initial_asset()) {
                Some(a) => Some(a),
                None => session.role_assets().await?,
            };
            if let Some(snapshot) = role {
                asset = Some(snapshot.to_string());
                asset_status = json!("已更新");
            }
        }
        session.games(first, latest.as_deref()).await
    }
    .await;
    let challenge = result
        .as_ref()
        .is_err_and(|e| e.to_string().contains("安全验证"))
        || verify.is_some() && !verified_ok;
    let limited = result.as_ref().is_err_and(|e| e.to_string() == "请求受限");
    let tx = db.unchecked_transaction()?;
    let added = if let Ok(rows) = &result {
        if latest.is_none() {
            tx.execute(
                "DELETE FROM battle_backfill WHERE uid=?1
                 AND EXISTS(SELECT 1 FROM users WHERE uid=?1 AND first_day=?2)",
                params![id, first],
            )?;
        }
        store(&tx, id, rows)?
    } else {
        0
    };
    let mut current = session.auth.status();
    if limited {
        current["limitedUntil"] = json!(now() + 3600);
    }
    if old["expired"].is_number() && current["expired"].is_null() && result.is_ok() {
        tx.execute("DELETE FROM renewal_state WHERE uid=?", [id])?;
    }
    current["assetAttempt"] = asset_attempt;
    current["assetStatus"] = asset_status;
    current["at"] = json!(now());
    current["ok"] = json!(result.is_ok());
    current["added"] = json!(added);
    current["required"] = json!(challenge);
    current["reason"] = json!(if challenge {
        "等待安全验证"
    } else if limited {
        "请求受限，稍后重试"
    } else if current["expired"].is_number() {
        "游戏授权过期"
    } else if result.is_err() {
        "战绩请求失败"
    } else {
        "更新完成"
    });
    let failures = if result.is_ok() {
        0
    } else {
        num(&old, "errors") + 1
    };
    current["errors"] = json!(failures);
    need(tx.execute("UPDATE users SET game=?1,asset=coalesce(?2,asset),stats=?3,verified=?4,last_sync=unixepoch(),last_ok=CASE WHEN ?5 THEN unixepoch() ELSE last_ok END WHERE uid=?6 AND game=?7 AND NOT disabled AND closing IS NULL",params![serde_json::to_string(&session.auth).unwrap(),asset,current.to_string(),challenge,result.is_ok(),id,raw])?==1,"授权已变化")?;
    tx.commit()?;
    Ok(current)
}
// Refresh a stale cache only for active readers. Asset reads never advance last_ok.
pub async fn refresh_assets(app: App, id: i64) -> R<()> {
    if app.offline || id == 1 {
        return Ok(());
    }
    let _busy = lock(&app, id)?;
    let _permit = app.net.acquire().await.unwrap();
    let db = app.db()?;
    let row=db.query_row("SELECT game,stats FROM users WHERE uid=?1 AND game IS NOT NULL AND NOT disabled AND closing IS NULL AND NOT verified AND json_extract(stats,'$.expired') IS NULL AND coalesce(json_extract(asset,'$.at'),0)<unixepoch()-300 AND coalesce(json_extract(stats,'$.assetAttempt'),0)<unixepoch()-300",[id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?))).optional()?;
    let Some((raw, stats)) = row else {
        return Ok(());
    };
    let mut stats = parse(stats);
    if num(&stats, "limitedUntil") > now() {
        return Ok(());
    }
    let mut session = wegame::Session {
        app: &app,
        auth: serde_json::from_str(&raw).map_err(|_| err("授权失效"))?,
    };
    let mut verify = false;
    let asset = match async {
        match session.prepare().await? {
            Some(snapshot) => Ok(snapshot),
            None => session.assets().await,
        }
    }
    .await
    {
        Ok(a) => {
            stats["assetStatus"] = json!("已更新");
            Some(a.to_string())
        }
        Err(e) => {
            verify = e.to_string().contains("安全验证");
            if e.to_string() == "请求受限" {
                stats["limitedUntil"] = json!(now() + 3600);
            }
            stats["assetStatus"] = json!("更新失败，保留缓存");
            None
        }
    };
    for (k, v) in session.auth.status().as_object().unwrap() {
        stats[k] = v.clone();
    }
    stats["assetAttempt"] = json!(now());
    if verify {
        stats["reason"] = json!("等待安全验证");
    }
    if stats["expired"].is_number() {
        stats["reason"] = json!("游戏授权过期");
    }
    db.execute("UPDATE users SET game=?1,asset=coalesce(?2,asset),stats=?3,verified=?4 WHERE uid=?5 AND game=?6 AND NOT disabled AND closing IS NULL",params![serde_json::to_string(&session.auth).unwrap(),asset,stats.to_string(),verify,id,raw])?;
    Ok(())
}
