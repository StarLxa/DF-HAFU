use super::*;
pub fn seed(db: &Connection) -> R<()> {
    let db = db.unchecked_transaction()?;
    for (c, n) in [
        ("2201", "零号大坝-普通"),
        ("2211", "零号大坝-普通"),
        ("2202", "零号大坝-机密"),
        ("2212", "零号大坝-机密"),
        ("2231", "零号大坝-永夜"),
        ("2232", "零号大坝-永夜"),
        ("2233", "零号大坝-永夜"),
        ("2242", "零号大坝-水淹"),
        ("1901", "长弓溪谷-普通"),
        ("1911", "长弓溪谷-普通"),
        ("1902", "长弓溪谷-机密"),
        ("1912", "长弓溪谷-机密"),
        ("3901", "航天基地-机密"),
        ("3902", "航天基地-绝密"),
        ("3931", "航天基地-纵横巅峰赛"),
        ("8102", "巴克什-机密"),
        ("8103", "巴克什-绝密"),
        ("8803", "潮汐监狱-绝密"),
        ("8901", "AZ3核电站-普通"),
        ("8902", "AZ3核电站-机密"),
    ] {
        db.execute(
            "INSERT OR IGNORE INTO maps VALUES(?1,?2,?3,?4)",
            params![c, n, c == "3931", n.split('-').next()],
        )?;
    }
    db.execute_batch("CREATE VIEW IF NOT EXISTS classified AS
 SELECT g.*,m.thumb,COALESCE(m.label,'地图 '||g.map) label,COALESCE(m.special,1) excluded,m.code IS NULL unknown,
 (m.special=0 AND g.map<>'3931' AND COALESCE(g.manual,g.map IN(SELECT value FROM json_each(u.settings,'$.maps')))) accepted
 FROM games g JOIN users u USING(uid) LEFT JOIN maps m ON g.map=m.code WHERE g.at>=u.first_day;")?;
    if !db.query_row("SELECT EXISTS(SELECT 1 FROM users WHERE uid=1)", [], |r| {
        r.get::<_, bool>(0)
    })? {
        let mut s = users::default_settings("潮汐");
        s["visibility"] = json!("public");
        s["title"] = json!("潮汐的行动日志");
        s["uid"] = json!(false);
        db.execute("INSERT INTO users(uid,password,security,settings,first_day,demo,asset)VALUES(1,'','{}',?1,?2,1,?3)",params![s.to_string(),day()-86400*30,json!({"total":1027360000i64,"balance":137470000,"at":now()}).to_string()])?;
        db.execute("INSERT INTO names VALUES('demo',1,0)", [])?;
        db.execute(
            "INSERT INTO goals(id,uid,title,kind,start) VALUES(1,1,'赛季积累','net',?)",
            [day() - 86400 * 14],
        )?;
        db.execute(
            "INSERT INTO changes(uid,goal,at,amount,note)VALUES(1,1,?,100000000,'示例目标')",
            [day() - 86400 * 14],
        )?;
        for i in 0..96i64 {
            let code = ["2202", "2201", "3901", "2202", "3931", "2201", "2202"][i as usize % 7];
            let net = if i % 4 == 2 {
                -347800 - i * 313
            } else {
                823000 + i * 10341
            };
            db.execute(
                "INSERT INTO games VALUES(1,?1,?2,?3,?4,?5,?6,NULL)",
                params![
                    format!("demo{i}"),
                    now() - 1800 - i * 8680,
                    code,
                    net > 0,
                    (net + 420000).max(0),
                    net
                ],
            )?;
        }
    }
    db.execute("INSERT OR IGNORE INTO battle_details(uid,room,agent,kills,seconds)
      SELECT uid,room,CASE rowid%5 WHEN 0 THEN 10010 WHEN 1 THEN 10007 WHEN 2 THEN 40010 WHEN 3 THEN 20003 ELSE 30008 END,rowid%6,220+rowid*47%1000
      FROM games WHERE uid=1 AND EXISTS(SELECT 1 FROM users WHERE uid=1 AND demo)",[])?;
    db.commit()?;
    Ok(())
}
fn active(db: &Connection, id: i64) -> R<Option<i64>> {
    Ok(db
        .query_row(
            "SELECT id FROM goals WHERE uid=? AND closed IS NULL",
            [id],
            |r| r.get(0),
        )
        .optional()?)
}
fn summary(db: &Connection, id: i64, g: i64, private: bool, s: &V) -> R<V> {
    let mut o=db.query_row("SELECT title,kind,start,end,notice,note FROM goals WHERE uid=? AND id=?",params![id,g],|r|Ok(json!({"id":g,"title":r.get::<_,String>(0)?,"kind":r.get::<_,String>(1)?,"start":r.get::<_,i64>(2)?,"end":r.get::<_,Option<i64>>(3)?,"notice":r.get::<_,bool>(4)?})))?;
    if private {
        o["note"] = db.query_row(
            "SELECT note FROM goals WHERE id=? AND uid=?",
            params![g, id],
            |r| r.get::<_, String>(0).map(V::String),
        )?;
    }
    let goal: i64 = db.query_row(
        "SELECT sum(amount) FROM changes WHERE uid=? AND goal=?",
        params![id, g],
        |r| r.get(0),
    )?;
    let start = num(&o, "start");
    let at = now();
    let end = o["end"].as_i64().unwrap_or(i64::MAX).min(at);
    let net = o["kind"] == "net";
    let done = if net {
        let (gain,n):(i64,i64)=db.query_row("SELECT coalesce(sum(net),0),count(*) FROM classified WHERE uid=? AND accepted AND at BETWEEN ? AND ?",params![id,start,end],|r|Ok((r.get(0)?,r.get(1)?)))?;
        o["count"] = json!(n);
        Some(gain)
    } else {
        let sample=db.query_row("SELECT at,total,balance FROM samples WHERE uid=?1 AND at BETWEEN ?2 AND ?3 ORDER BY at DESC LIMIT 1",params![id,start,end],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?,r.get::<_,i64>(2)?))).optional()?;
        sample.map(|(at, total, balance)| {
            o["sampleAt"] = json!(at);
            if o["kind"] == "total" { total } else { balance }
        })
    };
    o["target"] = json!(goal);
    o["done"] = json!(done);
    o["state"] = json!(if start > at {
        "未开始"
    } else if done.is_some_and(|x| x >= goal) {
        "已达成"
    } else if end < at {
        "已到期"
    } else {
        "进行中"
    });
    if private || s["changes"] == true {
        o["changes"] = list(
            db,
            "SELECT at,amount,note,cents,rate FROM changes WHERE uid=? AND goal=? ORDER BY id DESC",
            params![id, g],
            |r| {
                Ok(
                    json!({"at":r.get::<_,i64>(0)?,"amount":r.get::<_,i64>(1)?,"note":if private||s["notes"]==true{r.get::<_,String>(2)?}else{String::new()},"cents":if private||s["yuan"]==true{r.get::<_,Option<i64>>(3)?}else{None},"rate":if private||s["yuan"]==true{r.get::<_,Option<i64>>(4)?}else{None}}),
                )
            },
        )?;
        if net && (private || s["games"] == true) {
            o["daily"] = list(
                db,
                "SELECT date(at,'unixepoch','+8 hours'),count(*),sum(net) FROM classified WHERE uid=? AND accepted AND at BETWEEN ? AND ? GROUP BY 1 ORDER BY 1 DESC",
                params![id, start, end],
                |r| {
                    Ok(json!([
                        r.get::<_, String>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, i64>(2)?
                    ]))
                },
            )?;
        }
    }
    if !private {
        for k in ["id", "notice"] {
            o.as_object_mut().unwrap().remove(k);
        }
    }
    Ok(o)
}
pub fn view(db: &Connection, viewer: i64, v: &V, h: &HeaderMap) -> R<V> {
    let id = users::resolve(db, txt(v, "name"))?;
    let s = users::check_public(db, id, viewer, h)?;
    let own = viewer == id && v["manage"] == true;
    let show = |k: &str| own || s[k] == true;
    // Owner actions are independent of the public field visibility preview.
    let can_act = |k: &str| id != 1 && (viewer == id || s[k] == true);
    let mut o = json!({"title":s["title"],"owner":id==viewer,"demo":id==1,"sync":can_act("sync"),"verify":can_act("verify")});
    if show("uid") {
        o["uid"] = json!(id)
    }
    let (asset,identity,verified,online):(String,String,bool,bool)=db.query_row("SELECT coalesce(asset,'{}'),coalesce(identity,'{}'),verified,game IS NOT NULL FROM users WHERE uid=?",[id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?)))?;
    let a = parse(asset);
    if show("nickname") {
        o["nickname"] = parse(identity)["name"].clone();
    }
    o["required"] = json!(online && verified && can_act("verify"));
    if v["entry"] == true && can_act("sync") && online && game::visit_due(db, id)? {
        o["autoSync"] = json!(true);
    }
    if online && can_act("sync") {
        o["syncWaitMs"] = json!(game::sync_wait_ms(db, id)?);
    }
    if !online {
        o["sync"] = json!(false);
    }
    for (k, f) in [("assets", "total"), ("balance", "balance")] {
        if show(k) {
            o[f] = a[f].clone();
            o["assetAt"] = a["at"].clone();
        }
    }
    if show("today") || show("yesterday") {
        // SUM is NULL for an empty day. A zero sum still represents recorded games.
        let start = day();
        let (today, yesterday): (Option<i64>, Option<i64>) = db.query_row(
            "SELECT sum(net) FILTER (WHERE at>=?2), sum(net) FILTER (WHERE at<?2)
             FROM classified WHERE uid=?1 AND NOT excluded AND at>=?3 AND at<?4",
            params![id, start, start - 86400, start + 86400],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if show("today") {
            o["today"] = json!(today.unwrap_or_default());
        }
        if show("yesterday") {
            o["yesterday"] = json!(yesterday.unwrap_or_default());
        }
        if show("today") && show("yesterday") {
            o["defaultIncomeDay"] = json!(if today.is_none() && yesterday.is_some() {
                "yesterday"
            } else {
                "today"
            });
        }
    }
    if let Some(g) = active(db, id)? {
        let kind: String = db.query_row(
            "SELECT kind FROM goals WHERE uid=? AND id=?",
            params![id, g],
            |r| r.get(0),
        )?;
        if show("goal")
            && (kind == "net"
                || kind == "total" && show("assets")
                || kind == "balance" && show("balance"))
        {
            o["goal"] = summary(db, id, g, own, &s)?;
        }
    } else if show("goal") {
        let third = txt(&s, "third");
        if third != "balance" || show("balance") {
            let start = match third {
                "week" => day() - 6 * 86400,
                "month" => db.query_row(
                    "SELECT unixepoch('now','+8 hours','start of month','-8 hours')",
                    [],
                    |r| r.get(0),
                )?,
                _ => 0,
            };
            let val=match third{"balance"=>a["balance"].clone(),"escape"=>db.query_row("SELECT coalesce(round(avg(escaped)*100,1),0) FROM classified WHERE uid=? AND NOT excluded",[id],|r|r.get(0))?,"count"=>db.query_row("SELECT count(*) FROM classified WHERE uid=? AND NOT excluded",[id],|r|r.get(0))?,_=>db.query_row("SELECT coalesce(sum(net),0) FROM classified WHERE uid=? AND NOT excluded AND at>=?",params![id,start],|r|r.get(0))?};
            o["third"] = json!([third, val]);
        }
    }
    // The public chart combines daily totals and match counts. Respect all
    // three visibility settings, including when the owner previews the page.
    let public_trend = v["manage"] != true && show("games") && show("today") && show("yesterday");
    if (own || public_trend) && v["trend"] == true {
        let start = day();
        o["day"] = json!(start);
        // Keep the same settlement rules as the today/yesterday cards.
        o["trend"] = list(
            db,
            "SELECT date(at,'unixepoch','+8 hours'),sum(net),count(*),sum(escaped)
            FROM classified WHERE uid=? AND NOT excluded AND at>=? AND at<? GROUP BY 1 ORDER BY 1",
            params![id, start - 29 * 86400, start + 86400],
            |r| {
                Ok(json!([
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i64>(3)?
                ]))
            },
        )?;
    }
    if show("games") {
        let size = num(v, "size").clamp(1, 60);
        let filter = if own { txt(v, "filter") } else { "" };
        let date = if own { txt(v, "date") } else { "" };
        let cond = " FROM classified LEFT JOIN battle_details USING(uid,room) WHERE uid=?1 AND (?2='' OR instr(label,?2)>0) AND (?3='' OR date(at,'unixepoch','+8 hours')=?3)";
        let count: i64 = db.query_row(
            &format!("SELECT count(*){cond}"),
            params![id, filter, date],
            |r| r.get(0),
        )?;
        let page = num(v, "page").clamp(1, ((count + size - 1) / size).max(1));
        o["page"] = json!(page);
        o["count"] = json!(count);
        o["matches"] = list(
            db,
            &format!(
                "SELECT room,at,label,escaped,gain,net,excluded,unknown,accepted,manual,thumb,agent,kills,seconds,map,started{cond} ORDER BY at DESC,room LIMIT ?4 OFFSET ?5"
            ),
            params![id, filter, date, size, (page - 1) * size],
            |r| {
                let mut m = json!({"at":r.get::<_,i64>(1)?,"map":r.get::<_,String>(2)?,"escaped":r.get::<_,bool>(3)?,"gain":r.get::<_,Option<i64>>(4)?,"net":r.get::<_,i64>(5)?,"excluded":r.get::<_,bool>(6)?,"unknown":r.get::<_,bool>(7)?,"included":r.get::<_,Option<bool>>(8)?.unwrap_or(false)});
                m["thumb"] = json!(r.get::<_, Option<String>>(10)?);
                m["agent"] = json!(r.get::<_, Option<u32>>(11)?);
                m["kills"] = json!(r.get::<_, Option<u32>>(12)?);
                m["seconds"] = json!(r.get::<_, Option<u32>>(13)?);
                m["started"] = json!(r.get::<_, Option<i64>>(15)?);
                let code = r.get::<_, String>(14)?;
                if m["included"] != true {
                    m["why"] = json!(if matches!(code.as_str(), "3931" | "3932") {
                        "巅峰赛采用模拟结算，不计入实际资产和账本。"
                    } else if m["unknown"] == true {
                        "尚未识别该地图或模式，暂不计入。"
                    } else if m["excluded"] == true {
                        "该模式已被平台地图规则排除。"
                    } else if r.get::<_, Option<bool>>(9)? == Some(false) {
                        "账本主人已手动排除这场对局。"
                    } else {
                        "该地图模式不在账本主人勾选的范围内。"
                    });
                }
                if own {
                    m["id"] = json!(r.get::<_, String>(0)?);
                    m["manual"] = json!(r.get::<_, Option<bool>>(9)?);
                }
                Ok(m)
            },
        )?;
    }
    Ok(o)
}
fn amount(v: &V, rate: i64) -> R<(i64, Option<i64>)> {
    let raw = txt(v, "amount").trim();
    let (value, cents) = if v["currency"] == "rmb" {
        let (a, b) = raw.split_once('.').unwrap_or((raw, ""));
        need(
            b.len() <= 2 && !a.is_empty() && a.bytes().chain(b.bytes()).all(|c| c.is_ascii_digit()),
            "请输入最多两位小数的人民币金额",
        )?;
        let n = format!("{a}{b:0<2}")
            .parse::<i64>()
            .map_err(|_| err("金额异常"))?;
        (
            n.checked_mul(rate)
                .and_then(|n| n.checked_add(50))
                .unwrap_or(0)
                / 100,
            Some(n),
        )
    } else {
        (raw.parse().unwrap_or(0), None)
    };
    need(
        (1..=1000000000000).contains(&value),
        "请输入正整数哈夫币，单笔不超过 1T",
    )?;
    Ok((value, cents))
}
pub fn change(db: &Connection, id: i64, op: &str, v: &V) -> R<V> {
    let mut s = users::settings(db, id)?;
    let current = active(db, id)?;
    let note = txt(v, "note").trim();
    need(note.chars().count() <= 100, "备注最多 100 字")?;
    match op {
        "range" => {
            let first = dt(v, "first")?;
            need(first <= now() && first >= 1609459200, "无效战绩起始时间")?;
            if let Some(g) = current {
                need(
                    first
                        <= db.query_row(
                            "SELECT start FROM goals WHERE uid=? AND id=?",
                            params![id, g],
                            |r| r.get::<_, i64>(0),
                        )?,
                    "起始时间不能晚于当前目标开始时间",
                )?;
            }
            // Only an explicit extension needs to read past the newest stored room.
            db.execute(
                "INSERT OR IGNORE INTO battle_backfill(uid,previous_start)
                 SELECT uid,first_day FROM users WHERE uid=?1 AND first_day>?2",
                params![id, first],
            )?;
            db.execute(
                "DELETE FROM battle_backfill WHERE uid=?1 AND previous_start<=?2",
                params![id, first],
            )?;
            db.execute(
                "UPDATE users SET first_day=?1 WHERE uid=?2",
                params![first, id],
            )?;
        }
        "rules" => {
            let maps = v["maps"].as_array().ok_or_else(|| err("请选择地图"))?;
            for c in maps {
                need(db.query_row("SELECT EXISTS(SELECT 1 FROM maps WHERE code=? AND NOT special AND code<>'3931')",[c.as_str().unwrap_or("")],|r|r.get(0))?,"此模式不允许计入")?;
            }
            let rate = num(v, "rate");
            need((1..=10000000).contains(&rate), "折算比例应为 1 至 1000 万")?;
            s["maps"] = json!(maps);
            s["rate"] = json!(rate);
            db.execute(
                "UPDATE users SET settings=?1 WHERE uid=?2",
                params![s.to_string(), id],
            )?;
        }
        "include" => {
            let room = txt(v, "room");
            need(db.query_row("SELECT EXISTS(SELECT 1 FROM classified WHERE uid=? AND room=? AND NOT excluded)",params![id,room],|r|r.get(0))?,"特殊或未识别模式不可计入")?;
            db.execute(
                "UPDATE games SET manual=?1 WHERE uid=?2 AND room=?3",
                params![v["manual"].as_bool(), id, room],
            )?;
        }
        "edit" => {
            let g = current.ok_or_else(|| err("无当前目标"))?;
            let title = txt(v, "title").trim();
            need(
                num(v, "id") == g && (1..=48).contains(&title.chars().count()),
                "请检查目标名称并刷新",
            )?;
            let start = dt(v, "start")?;
            let end = if txt(v, "end").is_empty() {
                None
            } else {
                Some(dt(v, "end")?)
            };
            need(
                end.is_none_or(|t| t > start)
                    && db.query_row(
                        "SELECT first_day<=? FROM users WHERE uid=?",
                        params![start, id],
                        |r| r.get(0),
                    )?,
                "时间超出统计范围",
            )?;
            db.execute(
                "UPDATE goals SET title=?1,start=?2,end=?3,note=?4,notice=0 WHERE id=?5 AND uid=?6",
                params![title, start, end, note, g, id],
            )?;
        }
        "goal" | "adjust" => {
            let rate = num(&s, "rate");
            let g = if op == "goal" {
                need(current.is_none(), "请先归档当前目标")?;
                let title = txt(v, "title").trim();
                let kind = txt(v, "kind");
                let start = dt(v, "start")?;
                let end = if txt(v, "end").is_empty() {
                    None
                } else {
                    Some(dt(v, "end")?)
                };
                need(
                    !title.is_empty()
                        && title.chars().count() <= 48
                        && ["net", "total", "balance"].contains(&kind),
                    "名称或类型无效",
                )?;
                let first: i64 =
                    db.query_row("SELECT first_day FROM users WHERE uid=?", [id], |r| {
                        r.get(0)
                    })?;
                need(
                    start >= first && end.is_none_or(|t| t > start),
                    "开始时间不得早于战绩范围，截止时间必须在开始之后",
                )?;
                db.execute(
                    "INSERT INTO goals(uid,title,kind,start,end,note)VALUES(?1,?2,?3,?4,?5,?6)",
                    params![id, title, kind, start, end, note],
                )?;
                db.last_insert_rowid()
            } else {
                current.ok_or_else(|| err("请先创建目标"))?
            };
            if op == "adjust" {
                need(num(v, "id") == g, "目标已变更，请刷新")?;
            }
            let (amount, cents) = amount(v, rate)?;
            let sign = if op == "adjust" && v["minus"] == true {
                -1
            } else {
                1
            };
            db.execute("INSERT INTO changes(uid,goal,at,amount,cents,rate,note) VALUES(?1,?2,?7,?3,?4,?5,?6)",params![id,g,amount*sign,cents,rate,note,if txt(v,"at").is_empty(){now()}else{dt(v,"at")?}])?;
            let total: i64 = db.query_row(
                "SELECT sum(amount) FROM changes WHERE uid=? AND goal=?",
                params![id, g],
                |r| r.get(0),
            )?;
            need(
                (1..=100000000000000).contains(&total),
                "目标总额必须为正数且不超过 100T",
            )?;
            db.execute(
                "UPDATE goals SET notice=0 WHERE uid=? AND id=?",
                params![id, g],
            )?;
        }
        "archive" | "dismiss" => {
            let g = current.ok_or_else(|| err("没有进行中的目标"))?;
            need(g == num(v, "id"), "目标已变更，请刷新")?;
            if op == "dismiss" {
                db.execute(
                    "UPDATE goals SET notice=1 WHERE uid=? AND id=?",
                    params![id, g],
                )?;
            } else {
                let mut snap = summary(db, id, g, true, &s)?;
                snap["closed"] = json!(now());
                snap["maps"] = s["maps"].clone();
                snap["cancel"] = json!(v["cancel"] == true);
                let rows = list(
                    db,
                    "SELECT room,at,label,gain,net FROM classified WHERE uid=? AND accepted AND at BETWEEN ? AND ?",
                    params![
                        id,
                        num(&snap, "start"),
                        snap["end"].as_i64().unwrap_or(now()).min(now())
                    ],
                    |r| {
                        Ok(json!([
                            r.get::<_, String>(0)?,
                            r.get::<_, i64>(1)?,
                            r.get::<_, String>(2)?,
                            r.get::<_, Option<i64>>(3)?,
                            r.get::<_, i64>(4)?
                        ]))
                    },
                )?;
                if snap["kind"] == "net" {
                    snap["basis"] = rows;
                }
                db.execute(
                    "UPDATE goals SET closed=unixepoch(),snapshot=?1 WHERE uid=?2 AND id=?3",
                    params![snap.to_string(), id, g],
                )?;
            }
        }
        "history" => {
            return list(
                db,
                "SELECT snapshot FROM goals WHERE uid=? AND closed IS NOT NULL ORDER BY closed DESC,id DESC",
                [id],
                |r| Ok(parse(r.get(0)?)),
            );
        }
        _ => return Err(deny()),
    }
    audit(db, id, &format!("账本 · {op}"))?;
    Ok(json!({}))
}
