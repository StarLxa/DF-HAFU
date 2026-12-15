PRAGMA journal_mode=WAL;
BEGIN IMMEDIATE;
CREATE TABLE IF NOT EXISTS users(
 uid INTEGER PRIMARY KEY AUTOINCREMENT, password TEXT NOT NULL, security TEXT NOT NULL,
 admin INTEGER NOT NULL DEFAULT 0, disabled INTEGER NOT NULL DEFAULT 0, closing INTEGER,
 created INTEGER DEFAULT (unixepoch()), settings TEXT NOT NULL, view_hash TEXT, edited INTEGER,
 first_day INTEGER NOT NULL, qq TEXT UNIQUE, role TEXT UNIQUE, identity TEXT,
 game TEXT, asset TEXT, stats TEXT DEFAULT '{}', verified INTEGER DEFAULT 0,
 due INTEGER DEFAULT 0, last_sync INTEGER DEFAULT 0, last_ok INTEGER DEFAULT 0,
 demo INTEGER DEFAULT 0
);
INSERT INTO sqlite_sequence(name,seq) SELECT 'users',10000 WHERE NOT EXISTS (SELECT 1 FROM sqlite_sequence WHERE name='users');
CREATE TABLE IF NOT EXISTS names(
 name TEXT PRIMARY KEY COLLATE NOCASE,uid INTEGER NOT NULL REFERENCES users ON DELETE CASCADE,
 slot INTEGER NOT NULL CHECK(slot BETWEEN 0 AND 2),UNIQUE(uid,slot)
);
CREATE TABLE IF NOT EXISTS sessions(
 id INTEGER PRIMARY KEY, digest TEXT NOT NULL UNIQUE,uid INTEGER NOT NULL REFERENCES users ON DELETE CASCADE,
 kind TEXT NOT NULL, created INTEGER DEFAULT(unixepoch()), expires INTEGER NOT NULL, device TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS member_sessions ON sessions(uid,kind);
CREATE TABLE IF NOT EXISTS maps(code TEXT PRIMARY KEY,label TEXT NOT NULL,special INTEGER NOT NULL,thumb TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS goals(
 id INTEGER PRIMARY KEY,uid INTEGER NOT NULL REFERENCES users ON DELETE CASCADE,title TEXT NOT NULL,
 kind TEXT NOT NULL CHECK(kind IN ('net','total','balance')),start INTEGER NOT NULL,end INTEGER,
 closed INTEGER, snapshot TEXT, note TEXT NOT NULL DEFAULT '',notice INTEGER DEFAULT 0,
 UNIQUE(uid,id)
);
CREATE UNIQUE INDEX IF NOT EXISTS one_active ON goals(uid) WHERE closed IS NULL;
CREATE TABLE IF NOT EXISTS changes(
 id INTEGER PRIMARY KEY,uid INTEGER NOT NULL,goal INTEGER NOT NULL,at INTEGER NOT NULL,
 amount INTEGER NOT NULL,cents INTEGER,rate INTEGER,note TEXT NOT NULL,
 FOREIGN KEY(uid,goal) REFERENCES goals(uid,id) ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS games(
 uid INTEGER NOT NULL REFERENCES users ON DELETE CASCADE,room TEXT NOT NULL,
 at INTEGER NOT NULL,map TEXT NOT NULL,escaped INTEGER NOT NULL,gain INTEGER,net INTEGER NOT NULL,
 manual INTEGER,PRIMARY KEY(uid,room)
);
CREATE TABLE IF NOT EXISTS battle_details(
 uid INTEGER NOT NULL, room TEXT NOT NULL, agent INTEGER, kills INTEGER, seconds INTEGER, started INTEGER,
 PRIMARY KEY(uid,room), FOREIGN KEY(uid,room) REFERENCES games(uid,room) ON DELETE CASCADE
);
CREATE INDEX IF NOT EXISTS game_time ON games(uid,at DESC,room);
-- A requested extension of the history range survives restarts and verification.
CREATE TABLE IF NOT EXISTS battle_backfill(
 uid INTEGER PRIMARY KEY REFERENCES users ON DELETE CASCADE,
 previous_start INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS revisions(
 uid INTEGER NOT NULL REFERENCES users ON DELETE CASCADE,room TEXT NOT NULL,
 changed INTEGER DEFAULT(unixepoch()),old TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS audit(
 id INTEGER PRIMARY KEY,uid INTEGER REFERENCES users ON DELETE CASCADE,
 at INTEGER DEFAULT(unixepoch()),event TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS config(id INTEGER PRIMARY KEY CHECK(id=1),signup INTEGER DEFAULT 1,notice TEXT DEFAULT '',min_gap INTEGER DEFAULT 30,max_gap INTEGER DEFAULT 240);
INSERT OR IGNORE INTO config(id) VALUES(1);
CREATE TABLE IF NOT EXISTS reserved(name TEXT PRIMARY KEY COLLATE NOCASE);
INSERT OR IGNORE INTO reserved VALUES('admin'),('administrator'),('root'),('support'),('official'),('system'),('hafu'),('demo');
CREATE TABLE IF NOT EXISTS tickets(id TEXT PRIMARY KEY,uid INTEGER REFERENCES users ON DELETE CASCADE,purpose TEXT,proof TEXT,expires INTEGER);
CREATE TABLE IF NOT EXISTS limits(key TEXT PRIMARY KEY,n INTEGER,until INTEGER);
CREATE TABLE IF NOT EXISTS samples(
 uid INTEGER NOT NULL REFERENCES users ON DELETE CASCADE, at INTEGER NOT NULL, total INTEGER NOT NULL, balance INTEGER NOT NULL, PRIMARY KEY(uid,at)
);
CREATE TRIGGER IF NOT EXISTS sample_assets AFTER UPDATE OF asset ON users
WHEN NEW.asset IS NOT NULL AND NEW.asset IS NOT OLD.asset
BEGIN
 INSERT OR REPLACE INTO samples(uid, at, total, balance)
 VALUES(NEW.uid,json_extract(NEW.asset,'$.at'),json_extract(NEW.asset,'$.total'),json_extract(NEW.asset,'$.balance'));
END;

CREATE TABLE IF NOT EXISTS renewal_config(id INTEGER PRIMARY KEY CHECK(id=1), minutes INTEGER NOT NULL CHECK(minutes BETWEEN 15 AND 720));
INSERT OR IGNORE INTO renewal_config VALUES(1,60);
CREATE TABLE IF NOT EXISTS renewal_state(
 uid INTEGER PRIMARY KEY REFERENCES users ON DELETE CASCADE,
 attempted INTEGER, failures INTEGER NOT NULL DEFAULT 0, retry INTEGER, halted INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS renewal_log(
 id INTEGER PRIMARY KEY,uid INTEGER NOT NULL REFERENCES users ON DELETE CASCADE,
 at INTEGER NOT NULL,kind TEXT NOT NULL,ok INTEGER NOT NULL,reason TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS renewal_recent ON renewal_log(uid,id DESC);
DROP VIEW IF EXISTS renewal_queue;
CREATE VIEW renewal_queue AS
 SELECT u.uid, CASE
 WHEN u.verified OR u.disabled OR u.closing IS NOT NULL OR coalesce(s.halted,0) THEN NULL
 WHEN json_extract(u.stats,'$.limitedUntil')>unixepoch() THEN json_extract(u.stats,'$.limitedUntil')
 WHEN s.retry IS NOT NULL THEN s.retry
 WHEN json_extract(u.stats,'$.expired') IS NOT NULL THEN 0
 ELSE max(coalesce(s.attempted,0),coalesce(json_extract(u.stats,'$.refreshed'),0),coalesce(json_extract(u.stats,'$.login'),u.created))+c.minutes*60 END AS scheduled,
 coalesce(s.failures,0) AS failures,coalesce(s.halted,0) AS halted
 FROM users u CROSS JOIN renewal_config c LEFT JOIN renewal_state s ON s.uid=u.uid
 WHERE u.game IS NOT NULL AND NOT u.demo;
PRAGMA user_version=2;
COMMIT;
