mod delta;
mod game;
mod ledger;
mod map_index;
mod origin;
mod request_log;
mod users;
mod web;
mod wegame;
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, State},
    http::{HeaderMap, StatusCode},
    response::{Html, IntoResponse, Response},
    routing::{get, post},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use blake2::{Blake2s256, Digest};
use chrono::{NaiveDateTime, Utc};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value as V, json};
use std::{collections::HashMap, sync::Arc, time::Duration};
use tokio::sync::{Mutex, Semaphore};

#[cfg(test)]
fn test_dir() -> std::path::PathBuf {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(".local/tmp");
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

type Failure = Box<dyn std::error::Error + Send + Sync>;
type ApiError = (StatusCode, Json<V>);
fn api_error(s: StatusCode, msg: impl ToString) -> ApiError {
    (s, Json(json!({"error":msg.to_string()})))
}
#[derive(Debug)]
struct ErrMsg(u16, String);
type R<T> = Result<T, ErrMsg>;
fn err(s: &str) -> ErrMsg {
    ErrMsg(422, s.into())
}
fn deny() -> ErrMsg {
    ErrMsg(403, "无访问权限".into())
}
fn need(ok: bool, msg: &str) -> R<()> {
    if ok { Ok(()) } else { Err(err(msg)) }
}
impl From<rusqlite::Error> for ErrMsg {
    fn from(e: rusqlite::Error) -> Self {
        if matches!(e, rusqlite::Error::QueryReturnedNoRows) {
            return ErrMsg(404, "未找到记录".into());
        }
        if e.sqlite_error_code() == Some(rusqlite::ErrorCode::ConstraintViolation) {
            return err("名称、绑定或目标已有占用，请刷新后重试");
        }
        eprintln!("数据库错误 {:?}", e.sqlite_error_code());
        ErrMsg(500, "数据库操作失败".into())
    }
}
impl From<ApiError> for ErrMsg {
    fn from(e: ApiError) -> Self {
        ErrMsg(e.0.as_u16(), txt(&e.1.0, "error").into())
    }
}
impl IntoResponse for ErrMsg {
    fn into_response(self) -> Response {
        (
            StatusCode::from_u16(self.0).unwrap_or(StatusCode::BAD_REQUEST),
            Json(json!({"error":self.1})),
        )
            .into_response()
    }
}
fn now() -> i64 {
    Utc::now().timestamp()
}
fn day() -> i64 {
    (now() + 28800) / 86400 * 86400 - 28800
}
fn txt<'a>(v: &'a V, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}
fn num(v: &V, k: &str) -> i64 {
    v[k].as_i64()
        .or_else(|| txt(v, k).parse().ok())
        .unwrap_or(0)
}
fn dt(v: &V, k: &str) -> R<i64> {
    NaiveDateTime::parse_from_str(txt(v, k), "%Y-%m-%dT%H:%M")
        .map(|d| d.and_utc().timestamp() - 28800)
        .map_err(|_| err("请填写有效的北京时间"))
}
fn parse(raw: String) -> V {
    serde_json::from_str(&raw).unwrap_or(V::Null)
}
fn random() -> String {
    let mut b = [0u8; 32];
    getrandom::fill(&mut b).expect("系统随机数不可用");
    URL_SAFE_NO_PAD.encode(b)
}
fn hash(s: &str) -> String {
    URL_SAFE_NO_PAD.encode(Blake2s256::digest(s.as_bytes()))
}
fn cookie(h: &HeaderMap, key: &str) -> String {
    h.get_all("cookie")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .find_map(|v| {
            v.trim()
                .split_once('=')
                .filter(|(k, _)| *k == key)
                .map(|(_, v)| hash(v))
        })
        .unwrap_or_default()
}
fn audit(db: &Connection, id: i64, event: &str) -> R<()> {
    db.execute(
        "INSERT INTO audit(uid,event) VALUES(?1,?2)",
        params![id, event],
    )?;
    Ok(())
}
fn list<P: rusqlite::Params>(
    db: &Connection,
    sql: &str,
    args: P,
    f: impl FnMut(&rusqlite::Row) -> rusqlite::Result<V>,
) -> R<V> {
    let mut st = db.prepare(sql)?;
    Ok(V::Array(
        st.query_map(args, f)?.collect::<Result<Vec<_>, _>>()?,
    ))
}
#[derive(Clone)]
struct App {
    path: Arc<std::path::PathBuf>,
    qr: Arc<Mutex<HashMap<String, game::Flow>>>,
    net: Arc<Semaphore>,
    busy: Arc<std::sync::Mutex<std::collections::HashSet<i64>>>,
    client: reqwest::Client,
    offline: bool,
}
impl App {
    fn db(&self) -> R<Connection> {
        let db = Connection::open(self.path.as_ref())?;
        db.busy_timeout(Duration::from_secs(6))?;
        db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA secure_delete=ON;")?;
        Ok(db)
    }
}
fn throttle(db: &Connection, key: &str, max: i64, seconds: i64) -> R<()> {
    let n:i64=db.query_row("INSERT INTO limits VALUES(?1,1,unixepoch()+?2) ON CONFLICT(key) DO UPDATE SET n=CASE WHEN until<=unixepoch() THEN 1 ELSE n+1 END,until=CASE WHEN until<=unixepoch() THEN excluded.until ELSE until END RETURNING n",params![key,seconds],|r|r.get(0))?;
    if n > max {
        return Err(ErrMsg(429, "操作过于频繁，请稍后重试".into()));
    }
    Ok(())
}
fn sync_api(app: App, op: String, h: HeaderMap, mut b: V) -> R<(V, String)> {
    let mut db = app.db()?;
    let mut out = String::new();
    let auth = cookie(&h, "hafu");
    let name = txt(&b, "name").trim().to_ascii_lowercase();
    if matches!(
        op.as_str(),
        "login" | "register" | "questions" | "recover" | "unlock" | "challenge"
    ) {
        throttle(
            &db,
            &format!("{}:{}", op, hash(&name)),
            if op == "challenge" { 30 } else { 10 },
            300,
        )?;
    }
    if op == "questions" {
        users::consume(&db, txt(&b, "challenge"), "captcha", txt(&b, "answer"))?;
    }
    if op == "recover" {
        let method = if b["method"] == "qq" { "qq" } else { "answers" };
        let id = users::consume(&db, txt(&b, "ticket"), method, &name)?.ok_or_else(deny)?;
        b["_verified"] = json!(id);
    }
    if matches!(op.as_str(), "password" | "questions-edit" | "close") {
        throttle(&db, &format!("security:{auth}"), 10, 300)?;
    }
    let read = matches!(
        op.as_str(),
        "view" | "home" | "me" | "security" | "history" | "admin" | "available"
    );
    let tx = db.transaction_with_behavior(if read {
        rusqlite::TransactionBehavior::Deferred
    } else {
        rusqlite::TransactionBehavior::Immediate
    })?;
    let me = users::who(&tx, &auth)?;
    let uid = me.unwrap_or(0);
    let v=match op.as_str(){
 "home"=>tx.query_row("SELECT signup,notice FROM config",[],|r|Ok(json!({"signup":r.get::<_,bool>(0)?,"notice":r.get::<_,String>(1)?,"login":uid>0,"offline":app.offline})))?,
 "view"=>ledger::view(&tx,uid,&b,&h)?,
 "available"|"register"|"login"|"logout"|"challenge"|"questions"|"recover"|"unlock"=>users::entry(&tx,&op,&b,&h,&mut out)?,
 _=>{
 if uid==0{return Err(ErrMsg(401,"请先登录".into()))}
 let (closing,admin):(Option<i64>,bool)=tx.query_row("SELECT closing,admin FROM users WHERE uid=?",[uid],|r|Ok((r.get(0)?,r.get(1)?)))?;
 if let Some(at)=closing{
 if op=="me"{return Ok((json!({"closing":at,"uid":uid}),out))}
 need(op=="restore"&&at>now(),"账号处于注销冷静期")?;
 }
 match op.as_str(){
 "me"|"settings"|"password"|"security"|"questions-edit"|"revoke"|"close"|"restore"=>users::account(&tx,uid,&op,&b,&auth)?,
 "admin"|"manage" if admin=>users::platform(&tx,uid,&op,&b)?,
 "edit"|"goal"|"adjust"|"archive"|"dismiss"|"history"|"include"|"range"|"rules"=>ledger::change(&tx,uid,&op,&b)?,
 _=>return Err(deny())
 }
 }
 };
    tx.commit()?;
    if op == "view"
        && !app.offline
        && v["autoSync"] != true
        && num(&v, "assetAt") < now() - 300
        && (v["owner"] == true || v["sync"] == true)
        && (v.get("total").is_some() || v.get("balance").is_some())
        && let Ok(id) = users::resolve(&db, &name)
    {
        tokio::spawn(request_log::task("assets", game::refresh_assets(app, id)));
    }
    Ok((v, out))
}
async fn api(
    State(app): State<App>,
    axum::Extension(site): axum::Extension<origin::Site>,
    Path(op): Path<String>,
    h: HeaderMap,
    Json(b): Json<V>,
) -> R<Response> {
    let host = h.get("host").and_then(|v| v.to_str().ok()).unwrap_or("");
    let origin = h.get("origin").and_then(|v| v.to_str().ok()).unwrap_or("");
    if !site.allows(host, origin) || h.get("x-hafu").is_none_or(|v| v != "2") {
        return Err(deny());
    }
    let mut res = if matches!(
        op.as_str(),
        "qr" | "poll"
            | "confirm"
            | "cancel"
            | "disconnect"
            | "sync"
            | "verify"
            | "backup"
            | "auth-check"
            | "auth-refresh"
    ) {
        Json(game::action(app, &op, &b, &h).await?).into_response()
    } else {
        static JOBS: Semaphore = Semaphore::const_new(8);
        let _permit = JOBS.acquire().await.unwrap();
        let (v, c) = tokio::task::spawn_blocking(move || sync_api(app, op, h, b))
            .await
            .map_err(|_| err("服务繁忙"))??;
        let mut r = Json(v).into_response();
        if !c.is_empty() {
            let c = if site.secure() {
                format!("{c}; Secure")
            } else {
                c
            };
            r.headers_mut()
                .insert("set-cookie", c.parse().map_err(|_| err("登录状态异常"))?);
        }
        r
    };
    res.headers_mut()
        .insert("cache-control", "no-store".parse().unwrap());
    Ok(res)
}
fn setup(path: std::path::PathBuf, offline: bool) -> R<App> {
    let app = App {
        path: Arc::new(path),
        qr: Default::default(),
        net: Arc::new(Semaphore::new(3)),
        busy: Default::default(),
        client: reqwest::Client::builder()
            .user_agent(delta::LOGIN_AGENT)
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(15))
            .build()
            .unwrap(),
        offline,
    };
    let db = app.db()?;
    let version: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    need(
        version == 2
            || version == 0
                && db.query_row(
                    "SELECT count(*) FROM sqlite_master WHERE type='table'",
                    [],
                    |r| r.get::<_, i64>(0),
                )? == 0,
        "拒绝使用其他版本的数据库",
    )?;
    db.execute_batch(include_str!("schema.sql"))?;
    ledger::seed(&db)?;
    Ok(app)
}
#[tokio::main]
async fn main() {
    let port: u16 = std::env::var("HAFU_PORT")
        .unwrap_or("3210".into())
        .parse()
        .unwrap();
    let dir = std::path::PathBuf::from(std::env::var("HAFU_DIR").unwrap_or("data".into()));
    std::fs::create_dir_all(&dir).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let app = setup(
        dir.join("hafu-v2.sqlite3"),
        std::env::var_os("HAFU_OFFLINE").is_some(),
    )
    .unwrap();
    if let Ok(user) = std::env::var("HAFU_OWNER") {
        let db = app.db().unwrap();
        need(db.execute("UPDATE users SET admin=1 WHERE uid=(SELECT uid FROM names WHERE slot=0 AND name=?1) AND demo=0",[user]).unwrap()==1,"用户不存在").unwrap();
        return;
    }
    let site = origin::Site::configured();
    if site.secure() {
        let ready: bool = app
            .db()
            .unwrap()
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM users WHERE admin AND NOT demo AND NOT disabled)",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(ready, "管理员尚未初始化");
    }
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .unwrap();
    request_log::start(&dir);
    tokio::spawn(game::worker(app.clone()));
    for index in [map_index::Index::Maps, map_index::Index::Agents] {
        tokio::spawn(map_index::worker(app.clone(), index));
    }
    let router = Router::new()
        .route("/api/{op}", post(api))
        .route("/agents.json", get(map_index::agents))
        .merge(web::routes())
        .fallback(get(|| async {
            (
                [
                    ("x-frame-options", "DENY"),
                    ("referrer-policy", "no-referrer"),
                    ("cache-control", "no-store"),
                ],
                Html(include_str!("../web/index.html")),
            )
        }))
        .layer(axum::Extension(site))
        .layer(DefaultBodyLimit::max(65536))
        .layer(axum::middleware::from_fn(request_log::incoming))
        .with_state(app);
    println!("HAFU Beta 2.2 · http://127.0.0.1:{port}");
    axum::serve(listener, router).await.unwrap();
}
