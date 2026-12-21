use crate::roblox;
use anyhow::{Context, Result, bail, ensure};

const PREFIX: &str = "roblox://experiences/start?";

#[derive(Default)]
pub enum Destination {
    #[default]
    Home,
    Place(i64),
    Private(i64, PrivateCode),
    Share(Option<i64>, String),
    User(i64),
    Username(String),
}

pub enum PrivateCode {
    Link(String),
    Access(String),
}

impl Destination {
    pub fn place(value: &str) -> Result<Self> {
        if value.trim().is_empty() {
            Ok(Self::Home)
        } else {
            Ok(Self::Place(place_id(value)?))
        }
    }

    pub fn private(place: &str, input: &str) -> Result<Self> {
        let place = if place.trim().is_empty() {
            None
        } else {
            Some(place_id(place)?)
        };
        let input = input.trim();
        if valid_code(input) {
            let place = place.context("Enter the Place ID for this private server code.")?;
            let code = if is_uuid(input) {
                PrivateCode::Access(input.to_owned())
            } else {
                PrivateCode::Link(input.to_owned())
            };
            return Ok(Self::Private(place, code));
        }
        let link = input
            .strip_prefix("https://www.roblox.com/")
            .or_else(|| input.strip_prefix("https://roblox.com/"))
            .context("Enter a private server code or an HTTPS Roblox private server link.")?;
        let (path, query) = link
            .split('#')
            .next()
            .unwrap_or("")
            .split_once('?')
            .context("The private server link has no code.")?;
        if path == "share" {
            ensure!(
                parameter(query, "type")?.eq_ignore_ascii_case("Server"),
                "Paste a Roblox server share link."
            );
            return Ok(Self::Share(place, checked_code(parameter(query, "code")?)?));
        }
        let path_place = path
            .strip_prefix("games/")
            .and_then(|path| path.split('/').next())
            .context("Paste a Roblox private server link.")?;
        let link_place = place_id(path_place)?;
        let code = checked_code(parameter(query, "privateServerLinkCode")?)?;
        Ok(Self::Private(
            place.unwrap_or(link_place),
            PrivateCode::Link(code),
        ))
    }

    pub fn user(value: &str) -> Result<Self> {
        let value = value.trim();
        if value.bytes().all(|byte| byte.is_ascii_digit()) {
            return Ok(Self::User(
                positive_id(value).context("Enter a username or positive User ID.")?,
            ));
        }
        ensure!(
            (1..=20).contains(&value.len())
                && value
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_'),
            "Enter a Roblox username or numeric User ID."
        );
        Ok(Self::Username(value.to_owned()))
    }

    pub(crate) fn log_target(&self) -> String {
        match self {
            Self::Home => "PlaceID: roblox_home".into(),
            Self::Place(id) | Self::Private(id, _) | Self::Share(Some(id), _) => {
                format!("PlaceID: {id}")
            }
            Self::Share(None, _) => "Resolving private server".into(),
            Self::User(id) => format!("UserID: {id}"),
            Self::Username(name) => format!("Username: {name}"),
        }
    }

    pub fn uri(&self) -> Result<Option<String>> {
        let query = match self {
            Self::Home => return Ok(None),
            Self::Place(place) => format!("placeId={place}"),
            Self::Private(place, code) => private_query(*place, code),
            Self::Share(place, code) => {
                let invite = roblox::resolve_server_share(code)
                    .context("Roblox could not resolve this share link. Try a private server link with a link code.")?;
                share_query(&invite, *place)?
            }
            Self::User(id) => follow_query(*id),
            Self::Username(name) => {
                let id = roblox::user_id(name).context("Could not find that Roblox username.")?;
                crate::logging::Level::Success.log(format!("Resolved @{name} to user {id}."));
                follow_query(id)
            }
        };
        Ok(Some(format!("{PREFIX}{query}")))
    }
}

fn share_query(invite: &serde_json::Value, requested_place: Option<i64>) -> Result<String> {
    let response_place = invite["placeId"]
        .as_i64()
        .filter(|id| *id > 0)
        .or_else(|| invite["placeId"].as_str().and_then(positive_id));
    let place = requested_place
        .or(response_place)
        .context("Enter the Place ID for this server share link.")?;
    let code = if let Some(code) = invite["accessCode"].as_str() {
        PrivateCode::Access(checked_code(code)?)
    } else if let Some(code) = invite["linkCode"]
        .as_str()
        .or_else(|| invite["privateServerLinkCode"].as_str())
    {
        if is_uuid(code) {
            PrivateCode::Access(checked_code(code)?)
        } else {
            PrivateCode::Link(checked_code(code)?)
        }
    } else if let Some(code) = invite["linkCode"].as_u64() {
        PrivateCode::Link(code.to_string())
    } else {
        bail!("Roblox did not return a join code for this server share link.")
    };
    if requested_place.is_none() {
        crate::logging::Level::Info.log(format!("PlaceID: {place}"));
    }
    Ok(private_query(place, &code))
}

fn follow_query(id: i64) -> String {
    format!("request=RequestFollowUser&userId={id}")
}

fn private_query(place: i64, code: &PrivateCode) -> String {
    match code {
        PrivateCode::Link(code) => format!("placeId={place}&linkCode={code}"),
        PrivateCode::Access(code) => format!("placeId={place}&accessCode={code}"),
    }
}

fn positive_id(value: &str) -> Option<i64> {
    if !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    value.parse::<i64>().ok().filter(|id| *id > 0)
}

fn place_id(input: &str) -> Result<i64> {
    positive_id(input.trim()).context("Enter a positive numeric Place ID.")
}

fn is_uuid(value: &str) -> bool {
    value.len() == 36
        && value.bytes().enumerate().all(|(index, byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
}

fn valid_code(value: &str) -> bool {
    (1..=128).contains(&value.len())
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

fn checked_code(code: &str) -> Result<String> {
    ensure!(
        valid_code(code),
        "The private server code contains unexpected characters."
    );
    Ok(code.to_owned())
}

fn parameter<'a>(query: &'a str, key: &str) -> Result<&'a str> {
    let mut values = query.split('&').filter_map(|item| {
        let (name, value) = item.split_once('=')?;
        (name == key).then_some(value)
    });
    let value = values
        .next()
        .context("The private server link is missing a required field.")?;
    ensure!(
        values.next().is_none(),
        "The private server link repeats a field."
    );
    Ok(value)
}

#[cfg(test)]
mod tests;
