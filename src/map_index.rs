use crate::{App, Failure, now};
use serde_json::Value;
use std::{fs, path::Path, time::Duration};

const MAP_URL: &str = "https://jsonschema.qpic.cn/f17859b917badfa9a083ad92c9eca90b/558596903da9c0e12df38eee20dcfc36/map";
const AGENT_URL: &str = "https://jsonschema.qpic.cn/f17859b917badfa9a083ad92c9eca90b/b965f0631cd937fde49b54fe0b709276/agentInfo";
#[derive(Clone, Copy)]
pub enum Index {
    Maps,
    Agents,
}

impl Index {
    fn config(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Maps => (MAP_URL, "map-index.json", "地图"),
            Self::Agents => (AGENT_URL, "agent-index.json", "干员"),
        }
    }
}
pub async fn agents(axum::extract::State(app): axum::extract::State<App>) -> axum::Json<Value> {
    let file = app.path.with_file_name(Index::Agents.config().1);
    let doc = fs::read(file)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .filter(valid_agents)
        .unwrap_or_else(|| serde_json::from_str(include_str!("../web/agents.json")).unwrap());
    axum::Json(doc)
}
fn valid_agents(doc: &Value) -> bool {
    doc["data"].as_array().is_some_and(|rows| {
        !rows.is_empty()
            && rows.iter().all(|m| {
                m["id"].as_u64().is_some_and(|i| i > 0)
                    && m["name"].as_str().is_some_and(|s| !s.trim().is_empty())
                    && m["avatar2"]
                        .as_str()
                        .is_some_and(|u| u.starts_with("https://wegame.gtimg.com/"))
            })
    })
}

const MAX_BYTES: usize = 4 * 1024 * 1024;
const DAY: i64 = 86400;

// Beijing 01:00 is the previous UTC day's 17:00.
fn last_slot(at: i64) -> i64 {
    at - (at + 7 * 3600).rem_euclid(DAY)
}

fn validate(index: Index, bytes: &[u8]) -> Result<usize, Failure> {
    let doc: Value = serde_json::from_slice(bytes)?;
    if let Index::Agents = index {
        if !valid_agents(&doc) {
            return Err("干员索引异常".into());
        }
        return Ok(doc["data"].as_array().unwrap().len());
    }
    for key in ["solMap", "tdmMap"] {
        let maps = doc["map"][key].as_array().ok_or("缺少地图分组")?;
        if maps.is_empty()
            || maps
                .iter()
                .any(|m| m["mapName"].as_str().is_none_or(|n| n.trim().is_empty()))
        {
            return Err("地图分组异常".into());
        }
    }
    let details = doc["mapDetail"].as_array().ok_or("缺少地图详情")?;
    if details.is_empty()
        || details.iter().any(|m| {
            m["id"].as_u64().is_none_or(|id| id == 0)
                || m["name"].as_str().is_none_or(|n| n.trim().is_empty())
        })
    {
        return Err("地图详情异常".into());
    }
    Ok(details.len())
}

fn save(index: Index, path: &Path, bytes: &[u8]) -> Result<usize, Failure> {
    let count = validate(index, bytes)?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(tmp, path)?;
    Ok(count)
}

fn cached_at(index: Index, path: &Path) -> Option<i64> {
    let meta = path.metadata().ok()?;
    if meta.len() > MAX_BYTES as u64 {
        return None;
    }
    validate(index, &fs::read(path).ok()?).ok()?;
    Some(
        meta.modified()
            .ok()?
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_secs() as i64,
    )
}

async fn refresh(index: Index, client: &reqwest::Client, path: &Path) -> Result<usize, Failure> {
    let mut response = crate::request_log::send(client.get(index.config().0)).await?;
    if response.status() != reqwest::StatusCode::OK {
        return Err(format!("HTTP {}", response.status()).into());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        if bytes.len() + chunk.len() > MAX_BYTES {
            return Err("索引超出大小限制".into());
        }
        bytes.extend_from_slice(&chunk);
    }
    save(index, path, &bytes)
}

pub async fn worker(app: App, index: Index) {
    if app.offline {
        return;
    }
    let (_, name, label) = index.config();
    let path = app.path.with_file_name(name);
    let mut updated = cached_at(index, &path);
    loop {
        let at = now();
        let slot = last_slot(at);
        if updated.is_none_or(|t| t < slot || t > at) {
            match refresh(index, &app.client, &path).await {
                Ok(count) => {
                    updated = Some(now());
                    eprintln!("{label}索引已更新，{count} 条详情");
                }
                Err(e) => {
                    eprintln!("{label}索引更新失败，保留原文件，15 分钟后重试：{e}");
                    tokio::time::sleep(Duration::from_secs(900.min((slot + DAY - at) as u64)))
                        .await;
                }
            }
            continue;
        }
        // Recheck wall time after sleep/wake and system clock adjustments.
        tokio::time::sleep(Duration::from_secs((slot + DAY - at).min(60) as u64)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agents_index() {
        assert!(validate(Index::Agents, include_bytes!("../web/agents.json")).unwrap() >= 1);
        assert!(validate(Index::Agents, br#"{"data":[]}"#).is_err());
    }
    #[test]
    fn beijing_one_am() {
        let at = chrono::DateTime::parse_from_rfc3339("2026-12-16T01:00:00+08:00")
            .unwrap()
            .timestamp();
        assert_eq!(last_slot(at - 1), at - DAY);
        assert_eq!(last_slot(at), at);
        assert_eq!(last_slot(at + DAY - 1), at);
        assert_eq!(last_slot(at + DAY), at + DAY);
    }

    #[test]
    fn keep_valid_index_after_bad_response() {
        let path = std::env::temp_dir().join(format!("map-{}.json", crate::random()));
        let valid = r#"{"map":{"solMap":[{"mapName":"A"}],"tdmMap":[{"mapName":"B"}]},"mapDetail":[{"id":1,"name":"A"},{"id":1,"name":"A"}]}"#;
        assert_eq!(save(Index::Maps, &path, valid.as_bytes()).unwrap(), 2);
        assert!(cached_at(Index::Maps, &path).is_some());
        for bad in ["<html>", "{}", &valid.replace("\"id\":1", "\"id\":null")] {
            assert!(save(Index::Maps, &path, bad.as_bytes()).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), valid);
        }
        fs::remove_file(path).unwrap();
    }
}
