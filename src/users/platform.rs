use super::*;
fn members(db: &Connection) -> R<V> {
    list(db, "SELECT u.uid, name, admin, disabled, closing, qq IS NOT NULL AS bound,
        game IS NOT NULL AS online, stats, last_ok, created,
        (SELECT group_concat(name) FROM names n WHERE n.uid=u.uid AND slot>0) AS aliases,
        json_extract(settings,'$.visibility') AS visibility,
        (SELECT count(*) FROM sessions s WHERE s.uid=u.uid AND kind='login' AND expires>unixepoch()) AS sessions,
        (SELECT count(*) FROM games g WHERE g.uid=u.uid) AS matches, verified
        FROM users u JOIN names USING(uid) WHERE NOT demo AND slot=0 ORDER BY u.uid DESC", [], |r| {
         Ok(json!({
             "uid":r.get::<_,i64>("uid")?,
             "name":r.get::<_,String>("name")?,
             "admin":r.get::<_,bool>("admin")?,
             "disabled":r.get::<_,bool>("disabled")?,
             "closing":r.get::<_,Option<i64>>("closing")?,
             "bound":r.get::<_,bool>("bound")?,
             "online":r.get::<_,bool>("online")?,
             "stats":parse(r.get("stats")?),
             "lastSuccess":r.get::<_,i64>("last_ok")?,
             "created":r.get::<_,i64>("created")?,
             "aliases":r.get::<_,Option<String>>("aliases")?,
             "visibility":r.get::<_,String>("visibility")?,
             "sessions":r.get::<_,i64>("sessions")?,
             "matches":r.get::<_,i64>("matches")?,
             "verify":r.get::<_,bool>("verified")?
         }))
    })
}

fn overview(db: &Connection) -> R<V> {
    let config = db.query_row("SELECT signup,notice FROM config", [], |r| {
        Ok(json!({"signup":r.get::<_,bool>(0)?,"notice":r.get::<_,String>(1)?}))
    })?;
    Ok(json!({
        "renewal":game::renewal::summary(db,0)?,
        "users":members(db)?,
        "maps":maps(db)?,
        "events":events(db,0)?,
        "reserved":list(db,"SELECT name FROM reserved ORDER BY name",[],|r|r.get::<_,String>(0).map(V::String))?,
        "config":config
    }))
}

pub fn platform(db: &Connection, id: i64, op: &str, v: &V) -> R<V> {
    if op == "admin" {
        return overview(db);
    }
    let target = num(v, "uid");
    match txt(v, "action") {
        action @ ("disable" | "enable" | "signout" | "private") => {
            need(target!=id && db.query_row("SELECT EXISTS(SELECT 1 FROM users WHERE uid=? AND NOT admin AND NOT demo AND closing IS NULL)",[target],|r|r.get::<_,bool>(0))?,"该账号不可操作")?;
            let label = match action {
                "private" => {
                    db.execute("UPDATE users SET settings=json_set(settings,'$.visibility','private') WHERE uid=?",[target])?;
                    db.execute("DELETE FROM sessions WHERE uid=? AND kind='view'", [target])?;
                    "主页设为私密"
                }
                "signout" => {
                    db.execute(
                        "DELETE FROM sessions WHERE uid=? AND kind='login'",
                        [target],
                    )?;
                    db.execute("DELETE FROM tickets WHERE uid=?", [target])?;
                    "强制退出登录"
                }
                _ => {
                    let disabled = action == "disable";
                    db.execute(
                        "UPDATE users SET disabled=?1 WHERE uid=?2",
                        params![disabled, target],
                    )?;
                    if disabled {
                        db.execute("DELETE FROM sessions WHERE uid=?", [target])?;
                        db.execute("DELETE FROM tickets WHERE uid=?", [target])?;
                        "禁用账号"
                    } else {
                        "恢复账号"
                    }
                }
            };
            audit(db, id, &format!("{label} · UID {target}"))?;
            return Ok(json!({}));
        }
        "transfer" => {
            confirm(db, id, v)?;
            need(target!=id&&db.execute("UPDATE users SET admin=1 WHERE uid=? AND NOT demo AND NOT disabled AND closing IS NULL",[target])?==1,"无法移交")?;
            db.execute("UPDATE users SET admin=0 WHERE uid=?", [id])?;
        }
        "config" => {
            if v.get("interval").is_some() {
                let interval = num(v, "interval");
                need(
                    (15..=720).contains(&interval),
                    "授权更新间隔需在 15–720 分钟内",
                )?;
                db.execute("UPDATE renewal_config SET minutes=?", [interval])?;
            }
            need(txt(v, "notice").chars().count() <= 300, "公告最多 300 字")?;
            db.execute(
                "UPDATE config SET signup=?1,notice=?2",
                params![v["signup"] == true, txt(v, "notice")],
            )?;
        }
        "reserve" => {
            let n = txt(v, "reserve").to_lowercase();
            available(db, &n, 0)?;
            db.execute("INSERT INTO reserved VALUES(?)", [n])?;
        }
        "release" => {
            db.execute("DELETE FROM reserved WHERE name=? AND name NOT IN ('admin','root','hafu','system','official','administrator','support','demo')",[txt(v,"reserve")])?;
        }
        "map" => {
            let c = txt(v, "code");
            let l = txt(v, "label").trim();
            need(
                !c.is_empty()
                    && c.len() <= 10
                    && c.bytes().all(|i| i.is_ascii_digit())
                    && (2..=36).contains(&l.chars().count()),
                "地图编号或名称不正确",
            )?;
            db.execute("INSERT INTO maps VALUES(?1,?2,?3,?4) ON CONFLICT(code) DO UPDATE SET label=excluded.label,special=excluded.special,thumb=excluded.thumb",params![c,l,c=="3931"||v["special"]==true,txt(v,"thumb")])?;
        }
        _ => return Err(deny()),
    }
    audit(
        db,
        id,
        &format!("平台操作 {} · {}", txt(v, "action"), target),
    )?;
    Ok(json!({}))
}
