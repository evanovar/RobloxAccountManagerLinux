use super::{CLIENT, get, parse_urls};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

pub const PAGE_SIZE: usize = 40;

#[derive(Clone)]
pub struct Game {
    pub place: i64,
    pub universe: Option<i64>,
    pub title: String,
    pub server: String,
}

pub struct Page {
    pub games: Vec<Game>,
    pub next: String,
}

pub fn browse(query: &str, session: &str, token: &str) -> Result<Vec<Page>, &'static str> {
    let mut request = if query.is_empty() {
        CLIENT.get("https://apis.roblox.com/explore-api/v1/get-sorts")
    } else {
        CLIENT
            .get("https://apis.roblox.com/search-api/omni-search")
            .query("searchQuery", query.chars().take(100).collect::<String>())
            .query("pageType", "all")
    };
    if !token.is_empty() {
        request = request.query("pageToken", token);
    }
    let mut response = request
        .query("sessionId", session)
        .call()
        .map_err(|error| match error {
            ureq::Error::StatusCode(429) => "Too many searches. Try again shortly.",
            _ => "Could not reach Roblox. Press Enter to retry.",
        })?;
    let data = response
        .body_mut()
        .with_config()
        .limit(8 * 1024 * 1024)
        .read_to_vec()
        .map_err(|_| "Could not read the games list.")?;
    parse(
        &serde_json::from_slice(&data).unwrap_or_default(),
        query.is_empty(),
    )
    .ok_or("Unexpected response from Roblox.")
}

fn id(value: &Value) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| value.as_str()?.parse().ok())
        .filter(|n| *n > 0)
}

fn parse(data: &Value, popular: bool) -> Option<Vec<Page>> {
    let mut records = Vec::new();
    if popular {
        let mut sorts = data["sorts"]
            .as_array()?
            .iter()
            .filter(|sort| sort["contentType"] == "Games");
        if let Some(sort) = sorts
            .clone()
            .find(|sort| sort["sortId"] == "top-playing-now")
            .or_else(|| sorts.next())
        {
            records.extend(sort["games"].as_array()?.iter());
        }
    } else {
        for group in data["searchResults"].as_array()? {
            if group["contentGroupType"] == "Game" {
                records.extend(group["contents"].as_array()?.iter());
            }
        }
    }
    let mut seen = HashSet::new();
    let games: Vec<_> = records
        .into_iter()
        .filter_map(|item| {
            let universe = id(&item["universeId"])?;
            let place = id(&item["rootPlaceId"])?;
            let title = item["name"].as_str()?.trim();
            (!title.is_empty() && seen.insert(universe)).then(|| Game {
                universe: Some(universe),
                place,
                title: title.to_owned(),
                server: String::new(),
            })
        })
        .collect();
    let mut pages: Vec<_> = games
        .chunks(PAGE_SIZE)
        .map(|games| Page {
            games: games.to_vec(),
            next: String::new(),
        })
        .collect();
    if !popular && let Some(last) = pages.last_mut() {
        last.next = data["nextPageToken"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
    }
    Some(pages)
}

pub fn icons(ids: &[i64]) -> HashMap<i64, String> {
    let values = ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",");
    let url = format!(
        "https://thumbnails.roblox.com/v1/games/icons?universeIds={values}&size=150x150&format=Png&isCircular=false"
    );
    get(&url, super::MAX_BYTES)
        .map(|data| parse_urls(ids, &data))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests;
