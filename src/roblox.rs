pub mod games;
use serde_json::Value;
use std::{collections::HashMap, sync::LazyLock, time::Duration};

pub const MAX_BYTES: u64 = 256 * 1024;

// public requests only, without account credentials
static CLIENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(8)))
        .build()
        .into()
});

pub fn download(url: &str) -> Option<Vec<u8>> {
    get(url, MAX_BYTES)
}

fn get(url: &str, limit: u64) -> Option<Vec<u8>> {
    CLIENT
        .get(url)
        .call()
        .ok()?
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()
        .ok()
}

pub fn game_name(place: i64) -> Option<String> {
    game_details(place).map(|(_, name)| name)
}

pub fn game_details(place: i64) -> Option<(i64, String)> {
    let url = format!("https://apis.roblox.com/universes/v1/places/{place}/universe");
    let universe =
        serde_json::from_slice::<Value>(&get(&url, 65536)?).ok()?["universeId"].as_i64()?;
    let url = format!("https://games.roblox.com/v1/games?universeIds={universe}");
    let response: Value = serde_json::from_slice(&get(&url, MAX_BYTES)?).ok()?;
    let game = response["data"]
        .as_array()?
        .iter()
        .find(|game| game["id"].as_i64() == Some(universe))?;
    let name = game["name"]
        .as_str()?
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    (!name.is_empty()).then_some((universe, name))
}

pub fn user_id(username: &str) -> Option<i64> {
    let response = CLIENT
        .post("https://users.roblox.com/v1/usernames/users")
        .header("Content-Type", "application/json")
        .send(serde_json::json!({"usernames": [username], "excludeBannedUsers": true}).to_string())
        .ok()?;
    let json = read_json(response)?;
    let user = json["data"].as_array()?.first()?;
    if !user["name"].as_str()?.eq_ignore_ascii_case(username) {
        return None;
    }
    user["id"].as_i64().filter(|id| *id > 0)
}

pub fn resolve_server_share(code: &str) -> Option<Value> {
    for payload in [
        serde_json::json!({"linkId": code, "linkType": "Server"}),
        serde_json::json!({"code": code, "type": "Server"}),
    ] {
        if let Some(invite) = resolve_share_request(&payload.to_string()) {
            return Some(invite);
        }
    }
    None
}

fn resolve_share_request(body: &str) -> Option<Value> {
    let request = || {
        CLIENT
            .post("https://apis.roblox.com/sharelinks/v1/resolve-link")
            .header("Content-Type", "application/json")
            .config()
            .http_status_as_error(false)
            .build()
    };
    let mut response = request().send(body).ok()?;
    if response.status() == 403
        && let Some(token) = response.headers().get("x-csrf-token")
    {
        response = request()
            .header("x-csrf-token", token.to_str().ok()?)
            .send(body)
            .ok()?;
    }
    if !response.status().is_success() {
        return None;
    }
    read_json(response)?
        .get("privateServerInviteData")
        .filter(|data| data.is_object())
        .cloned()
}

fn read_json(mut response: ureq::http::Response<ureq::Body>) -> Option<Value> {
    let data = response
        .body_mut()
        .with_config()
        .limit(MAX_BYTES)
        .read_to_vec()
        .ok()?;
    serde_json::from_slice(&data).ok()
}

pub fn username(id: i64) -> Option<String> {
    let data = get(&format!("https://users.roblox.com/v1/users/{id}"), 65536)?;
    let json: Value = serde_json::from_slice(&data).ok()?;
    let name = json["name"].as_str()?;
    (json["id"].as_i64() == Some(id)
        && !name.is_empty()
        && name.len() <= 32
        && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'))
    .then(|| name.to_owned())
}

fn parse_urls(ids: &[i64], data: &[u8]) -> HashMap<i64, String> {
    let json: Value = serde_json::from_slice(data).unwrap_or_default();
    json["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let id = item["targetId"].as_i64()?;
            let url = item["imageUrl"].as_str()?;
            let (host, _) = url.strip_prefix("https://")?.split_once('/')?;
            (ids.contains(&id)
                && item["state"] == "Completed"
                && host.ends_with(".rbxcdn.com")
                && host
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-')))
            .then(|| (id, url.to_owned()))
        })
        .collect()
}

pub fn headshots(ids: &[i64]) -> HashMap<i64, String> {
    let values = ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
    let url = format!(
        "https://thumbnails.roblox.com/v1/users/avatar-headshot?userIds={values}&size=100x100&format=Png&isCircular=true"
    );
    get(&url, 262144)
        .map(|data| parse_urls(ids, &data))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests;
