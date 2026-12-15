mod platform;
use super::*;
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier, password_hash::SaltString};
pub use platform::platform;
pub fn default_settings(name: &str) -> V {
    json!({"title":format!("{name}的三角洲账本"),"visibility":"private","rate":200000,"maps":["2201","2202","2211","2212"],"third":"week","assets":true,"balance":true,"today":true,"yesterday":true,"goal":true,"changes":true,"notes":false,"yuan":false,"games":true,"nickname":false,"uid":false,"sync":false,"verify":false})
}
fn secret(s: &str) -> R<String> {
    let mut salt = [0; 16];
    getrandom::fill(&mut salt).map_err(|_| err("随机数不可用"))?;
    Ok(Argon2::default()
        .hash_password(s.as_bytes(), &SaltString::encode_b64(&salt).unwrap())
        .map_err(|_| err("无法保存安全信息"))?
        .to_string())
}
fn matches_secret(s: &str, h: &str) -> bool {
    s.len() <= 1024
        && PasswordHash::new(h)
            .is_ok_and(|p| Argon2::default().verify_password(s.as_bytes(), &p).is_ok())
}
fn password(v: &V) -> R<String> {
    let p = txt(v, "password");
    need(
        p.trim().chars().count() >= 8 && p.len() <= 1024,
        "密码至少 8 个字符，最多 1024 字节",
    )?;
    need(p == txt(v, "repeat"), "两次密码不一致")?;
    secret(p)
}
fn questions(v: &V) -> R<V> {
    let q = |k| txt(v, k).trim();
    for k in ["q1", "q2", "a1", "a2"] {
        need(
            (2..=100).contains(&q(k).chars().count()),
            "问题和答案需 2 至 100 个字符",
        )?;
    }
    need(
        q("q1").to_lowercase() != q("q2").to_lowercase(),
        "两个问题不能相同",
    )?;
    Ok(
        json!({"q1":q("q1"),"q2":q("q2"),"a1":secret(&q("a1").to_lowercase())?,"a2":secret(&q("a2").to_lowercase())?}),
    )
}
pub fn who(db: &Connection, digest: &str) -> R<Option<i64>> {
    Ok(db.query_row("SELECT s.uid FROM sessions s JOIN users USING(uid) WHERE digest=? AND kind='login' AND expires>unixepoch() AND NOT disabled AND (closing IS NULL OR closing>unixepoch())",[digest],|r|r.get(0)).optional()?)
}
pub fn resolve(db: &Connection, name: &str) -> R<i64> {
    Ok(db.query_row("SELECT uid FROM names JOIN users USING(uid) WHERE name=? AND NOT disabled AND closing IS NULL",[name],|r|r.get(0))?)
}
pub fn settings(db: &Connection, id: i64) -> R<V> {
    Ok(parse(db.query_row(
        "SELECT settings FROM users WHERE uid=?",
        [id],
        |r| r.get(0),
    )?))
}
pub fn check_public(db: &Connection, uid: i64, viewer: i64, h: &HeaderMap) -> R<V> {
    let s = settings(db, uid)?;
    if uid != viewer {
        match txt(&s, "visibility") {
            "public" => {}
            "password" => {
                let key = cookie(h, &format!("view{uid}"));
                if !db.query_row("SELECT EXISTS(SELECT 1 FROM sessions WHERE uid=?1 AND digest=?2 AND kind='view' AND expires>unixepoch())",params![uid,key],|r|r.get::<_,bool>(0))?{return Err(ErrMsg(423,"请输入主页访问密码".into()))}
            }
            _ => return Err(deny()),
        }
    }
    Ok(s)
}
fn available(db: &Connection, s: &str, uid: i64) -> R<()> {
    need(
        (2..=24).contains(&s.len())
            && s.bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"_-".contains(&c)),
        "名称应为 2–24 位英文、数字、短横线或下划线",
    )?;
    need(!db.query_row("SELECT EXISTS(SELECT 1 FROM reserved WHERE name=?1 UNION ALL SELECT 1 FROM names WHERE name=?1 AND (uid<>?2 OR slot=0))",params![s,uid],|r|r.get(0))?,"该名称已被占用或保留")
}
fn session(db: &Connection, id: i64, h: &HeaderMap, out: &mut String, login: bool) -> R<()> {
    let t = random();
    let (key, kind, age) = if login {
        ("hafu".to_owned(), "login", 2592000)
    } else {
        (format!("view{id}"), "view", 86400)
    };
    let device = h
        .get("user-agent")
        .and_then(|h| h.to_str().ok())
        .unwrap_or("未知设备")
        .chars()
        .take(160)
        .collect::<String>();
    db.execute(
        "INSERT INTO sessions(uid,digest,kind,expires,device)VALUES(?1,?2,?3,unixepoch()+?4,?5)",
        params![id, hash(&t), kind, age, device],
    )?;
    *out = format!("{key}={t}; Path=/; HttpOnly; SameSite=Strict; Max-Age={age}");
    Ok(())
}
pub fn ticket(db: &Connection, id: Option<i64>, purpose: &str, proof: &str) -> R<String> {
    let t = random();
    db.execute(
        "INSERT INTO tickets VALUES(?1,?2,?3,?4,unixepoch()+180)",
        params![hash(&t), id, purpose, hash(proof)],
    )?;
    Ok(t)
}
pub fn consume(db: &Connection, t: &str, purpose: &str, proof: &str) -> R<Option<i64>> {
    let row=db.query_row("DELETE FROM tickets WHERE id=?1 AND purpose=?2 AND expires>unixepoch() RETURNING uid,proof",params![hash(t),purpose],|r|Ok((r.get::<_,Option<i64>>(0)?,r.get::<_,String>(1)?))).optional()?;
    match row {
        Some((id, p)) if p == hash(proof) => Ok(id),
        _ => Err(err("验证失败或已过期，请重新开始")),
    }
}
fn challenge(db: &Connection) -> R<V> {
    // Locally rendered numeric challenge, no external analytics.
    let mut bytes = [0u8; 6];
    getrandom::fill(&mut bytes).map_err(|_| err("随机数不可用"))?;
    let mut svg = String::from(
        "<svg xmlns='http://www.w3.org/2000/svg' width='168' height='44'><rect width='100%' height='100%' fill='#19313a'/>",
    );
    let mut digits = String::new();
    for (i, b) in bytes.iter().enumerate() {
        let n = (b % 10) as usize;
        digits.push_str(&n.to_string());
        let m = [63, 6, 91, 79, 102, 109, 125, 7, 127, 111][n];
        for (bit, line) in [
            "M0 0h12",
            "M12 0v12",
            "M12 12v12",
            "M0 24h12",
            "M0 12v12",
            "M0 0v12",
            "M0 12h12",
        ]
        .iter()
        .enumerate()
        {
            if m & (1 << bit) != 0 {
                svg.push_str(&format!("<path transform='translate({} {}) rotate({})' stroke='#72f6cf' stroke-width='3' d='{line}'/>",10+i*27,7+b%6,(*b as i32%17)-8));
            }
        }
    }
    svg.push_str("</svg>");
    Ok(
        json!({"challenge":ticket(db,None,"captcha",&digits)?,"image":format!("data:image/svg+xml;base64,{}",base64::engine::general_purpose::STANDARD.encode(svg))}),
    )
}
pub fn entry(db: &Connection, op: &str, v: &V, h: &HeaderMap, out: &mut String) -> R<V> {
    let name = txt(v, "name").trim().to_ascii_lowercase();
    let p = txt(v, "password");
    match op {
        "available" => {
            available(db, &name, who(db, &cookie(h, "hafu"))?.unwrap_or(0))?;
        }
        "register" => {
            need(
                db.query_row("SELECT signup FROM config", [], |r| r.get(0))?,
                "暂未开放注册",
            )?;
            available(db, &name, 0)?;
            let mut s = default_settings(&name);
            if !txt(v, "title").trim().is_empty() {
                s["title"] = json!(title(v)?);
            }
            let pw = password(v)?;
            let security = questions(v)?;
            db.execute(
                "INSERT INTO users(password,security,settings,first_day) VALUES(?1,?2,?3,?4)",
                params![pw, security.to_string(), s.to_string(), day()],
            )?;
            let uid = db.last_insert_rowid();
            db.execute("INSERT INTO names VALUES(?1,?2,0)", params![name, uid])?;
            if uid == 10001 {
                db.execute("UPDATE users SET admin=1 WHERE uid=10001", [])?;
            }
            audit(db, uid, "注册账号")?;
            session(db, uid, h, out, true)?;
            return Ok(json!({"uid":uid}));
        }
        "login" => {
            let row=db.query_row("SELECT uid,password FROM users JOIN names USING(uid) WHERE name=? AND slot=0 AND NOT disabled AND NOT demo AND (closing IS NULL OR closing>unixepoch())",[&name],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?))).optional()?;
            let (id, pw) = row
                .filter(|(_, pw)| matches_secret(p, pw))
                .ok_or_else(|| err("账号或密码错误，或账号不可用"))?;
            drop(pw);
            session(db, id, h, out, true)?;
            audit(db, id, "登录")?;
            db.execute(
                "DELETE FROM limits WHERE key=?",
                [format!("login:{}", hash(&name))],
            )?;
        }
        "logout" => {
            db.execute("DELETE FROM sessions WHERE digest=?", [cookie(h, "hafu")])?;
            *out = "hafu=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0".into();
        }
        "unlock" => {
            let id = resolve(db, &name)?;
            let hashed: Option<String> =
                db.query_row("SELECT view_hash FROM users WHERE uid=?", [id], |r| {
                    r.get(0)
                })?;
            need(
                hashed.is_some_and(|s| matches_secret(p, &s)),
                "访问密码错误",
            )?;
            session(db, id, h, out, false)?;
        }
        "challenge" => return challenge(db),
        "questions" => {
            let id = resolve(db, &name)?;
            let q = parse(db.query_row(
                "SELECT security FROM users WHERE uid=? AND NOT demo",
                [id],
                |r| r.get(0),
            )?);
            return Ok(
                json!({"q1":q["q1"],"q2":q["q2"],"ticket":ticket(db,Some(id),"answers",&name)?}),
            );
        }
        "recover" => {
            let id = num(v, "_verified");
            need(id > 0, "验证失败")?;
            if v["method"] != "qq" {
                let q = parse(db.query_row(
                    "SELECT security FROM users WHERE uid=? AND NOT disabled AND closing IS NULL",
                    [id],
                    |r| r.get(0),
                )?);
                let ok = matches_secret(&txt(v, "a1").trim().to_lowercase(), txt(&q, "a1"))
                    & matches_secret(&txt(v, "a2").trim().to_lowercase(), txt(&q, "a2"));
                need(ok, "答案不正确，请重新验证")?;
            }
            reset(db, id, &password(v)?)?;
            audit(db, id, "找回密码")?;
        }
        _ => return Err(deny()),
    }
    Ok(json!({"ok":true}))
}
fn title(v: &V) -> R<String> {
    let s = txt(v, "title").trim();
    need((1..=48).contains(&s.chars().count()), "标题限 1–48 个字符")?;
    Ok(s.to_owned())
}
fn reset(db: &Connection, uid: i64, pw: &str) -> R<()> {
    need(
        db.execute(
            "UPDATE users SET password=?1 WHERE uid=?2 AND NOT disabled AND closing IS NULL",
            params![pw, uid],
        )? == 1,
        "账号不可用",
    )?;
    db.execute("DELETE FROM sessions WHERE uid=?", [uid])?;
    db.execute("DELETE FROM tickets WHERE uid=?", [uid])?;
    Ok(())
}
fn confirm(db: &Connection, id: i64, v: &V) -> R<()> {
    let pw: String = db.query_row("SELECT password FROM users WHERE uid=?", [id], |r| r.get(0))?;
    need(matches_secret(txt(v, "current"), &pw), "当前密码不正确")
}
pub fn account(db: &Connection, id: i64, op: &str, v: &V, auth: &str) -> R<V> {
    match op {
        "me" => {
            let mut me=db.query_row("SELECT admin,settings,first_day,view_hash IS NOT NULL,identity,game IS NOT NULL,asset,stats,verified,last_ok,edited FROM users WHERE uid=?",[id],|r|{
 Ok(json!({"uid":id,"admin":r.get::<_,bool>(0)?,"settings":parse(r.get(1)?),"first":r.get::<_,i64>(2)?,"hasPass":r.get::<_,bool>(3)?,"identity":parse(r.get::<_,Option<String>>(4)?.unwrap_or_default()),"online":r.get::<_,bool>(5)?,"asset":parse(r.get::<_,Option<String>>(6)?.unwrap_or_default()),"stats":parse(r.get(7)?),"verify":r.get::<_,bool>(8)?,"lastSuccess":r.get::<_,i64>(9)?,"edited":r.get::<_,Option<i64>>(10)?}))
 })?;
            me["renewal"] = game::renewal::summary(db, id)?;
            me["names"] = list(
                db,
                "SELECT name FROM names WHERE uid=? ORDER BY slot",
                [id],
                |r| r.get::<_, String>(0).map(V::String),
            )?;
            me["maps"] = maps(db)?;
            return Ok(me);
        }
        "security" => {
            return Ok(
                json!({"sessions":list(db,"SELECT id,device,created,expires,digest=?2 FROM sessions WHERE uid=?1 AND kind='login' AND expires>unixepoch() ORDER BY created DESC",params![id,auth],|r|Ok(json!([r.get::<_,i64>(0)?,r.get::<_,String>(1)?,r.get::<_,i64>(2)?,r.get::<_,i64>(3)?,r.get::<_,bool>(4)?])))?,"events":events(db,id)?}),
            );
        }
        "settings" => {
            let mut s = settings(db, id)?;
            let vis = txt(v, "visibility");
            need(["public", "private", "password"].contains(&vis), "无效权限")?;
            s["visibility"] = json!(vis);
            s["title"] = json!(title(v)?);
            for k in [
                "uid",
                "assets",
                "balance",
                "goal",
                "changes",
                "notes",
                "yuan",
                "games",
                "nickname",
                "today",
                "yesterday",
                "sync",
                "verify",
            ] {
                s[k] = json!(v[k] == true)
            }
            need(
                ["week", "month", "net", "escape", "count", "balance"].contains(&txt(v, "third")),
                "无效卡片",
            )?;
            s["third"] = v["third"].clone();
            let aliases: Vec<String> = ["alias1", "alias2"]
                .iter()
                .map(|k| txt(v, k).trim().to_ascii_lowercase())
                .filter(|a| !a.is_empty())
                .collect();
            let old = list(
                db,
                "SELECT name FROM names WHERE uid=? AND slot>0 ORDER BY slot",
                [id],
                |r| r.get::<_, String>(0).map(V::String),
            )?;
            if old != json!(aliases) {
                let (count,edited):(i64,Option<i64>)=db.query_row("SELECT (SELECT count(*) FROM names WHERE uid=?1 AND slot>0),edited FROM users WHERE uid=?1",[id],|r|Ok((r.get(0)?,r.get(1)?)))?;
                if old
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|n| !aliases.iter().any(|a| n == a))
                {
                    need(
                        edited.is_none_or(|at| now() - at >= 2592000),
                        "修改或移除别名需间隔 30 天",
                    )?;
                }
                db.execute("DELETE FROM names WHERE uid=? AND slot>0", [id])?;
                for (i, a) in aliases.iter().enumerate() {
                    available(db, a, id)?;
                    db.execute("INSERT INTO names VALUES(?1,?2,?3)", params![a, id, i + 1])?;
                }
                if count != 0 || !aliases.is_empty() {
                    db.execute("UPDATE users SET edited=unixepoch() WHERE uid=?", [id])?;
                }
            }
            let pass = txt(v, "viewPass");
            if !pass.is_empty() {
                need(
                    (6..=128).contains(&pass.chars().count()),
                    "访问密码需 6 至 128 位",
                )?;
                let login: String =
                    db.query_row("SELECT password FROM users WHERE uid=?", [id], |r| r.get(0))?;
                need(!matches_secret(pass, &login), "主页密码不能与登录密码相同")?;
                db.execute(
                    "UPDATE users SET view_hash=?1 WHERE uid=?2",
                    params![secret(pass)?, id],
                )?;
            }
            if vis == "password" {
                need(
                    db.query_row(
                        "SELECT view_hash IS NOT NULL FROM users WHERE uid=?",
                        [id],
                        |r| r.get(0),
                    )?,
                    "请设置主页密码",
                )?;
            }
            db.execute("DELETE FROM sessions WHERE uid=? AND kind='view'", [id])?;
            db.execute(
                "UPDATE users SET settings=?1 WHERE uid=?2",
                params![s.to_string(), id],
            )?;
            audit(db, id, "更新主页")?;
        }
        "password" => {
            confirm(db, id, v)?;
            reset(db, id, &password(v)?)?;
            audit(db, id, "修改密码")?;
        }
        "questions-edit" => {
            confirm(db, id, v)?;
            db.execute(
                "UPDATE users SET security=?1 WHERE uid=?2",
                params![questions(v)?.to_string(), id],
            )?;
            db.execute("DELETE FROM tickets WHERE uid=?", [id])?;
            audit(db, id, "修改密保")?;
        }
        "revoke" => {
            db.execute("DELETE FROM sessions WHERE uid=?1 AND kind='login' AND digest<>?2 AND (?3=0 OR id=?3)",params![id,auth,num(v,"id")])?;
            audit(db, id, "撤销设备")?;
        }
        "close" => {
            confirm(db, id, v)?;
            need(
                db.query_row("SELECT NOT admin FROM users WHERE uid=?", [id], |r| {
                    r.get(0)
                })?,
                "请先将平台管理权限移交给其他用户",
            )?;
            db.execute(
                "UPDATE users SET closing=unixepoch()+604800,game=NULL,verified=0 WHERE uid=?",
                [id],
            )?;
            db.execute(
                "DELETE FROM sessions WHERE uid=?1 AND digest<>?2",
                params![id, auth],
            )?;
            db.execute("DELETE FROM tickets WHERE uid=?", [id])?;
            audit(db, id, "申请注销")?;
        }
        "restore" => {
            db.execute("UPDATE users SET closing=NULL WHERE uid=?", [id])?;
            audit(db, id, "撤销注销")?;
        }
        _ => return Err(deny()),
    }
    Ok(json!({"ok":true}))
}
fn events(db: &Connection, id: i64) -> R<V> {
    list(
        db,
        "SELECT at,uid,event FROM audit WHERE (?1=0 OR uid=?1) ORDER BY id DESC LIMIT 60",
        [id],
        |r| {
            Ok(json!([
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?
            ]))
        },
    )
}
fn maps(db: &Connection) -> R<V> {
    list(
        db,
        "SELECT code,label,special,thumb FROM maps ORDER BY code",
        [],
        |r| {
            Ok(json!([
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, bool>(2)?,
                r.get::<_, String>(3)?
            ]))
        },
    )
}
