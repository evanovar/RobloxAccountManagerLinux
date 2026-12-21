use adw::{gio, glib, prelude::*};
use anyhow::{Context, Result, ensure};
use glib::variant::ObjectPath;
use std::{collections::HashMap, path::Path};

fn attributes(directory: &Path) -> Result<glib::Variant> {
    let key = std::path::absolute(directory.join("data/mocktail/auth/roblox.cookie"))?;
    let profile = key.to_str().context("Invalid Nightcap keyring path")?;
    Ok((HashMap::from([
        ("xdg:schema", "space.bigrat.mocktail.Cookie"),
        ("profile", profile),
    ]),)
        .to_variant())
}

// match Nightcap's exact key without retrieving the saved session
pub fn clear(directory: &Path) -> Result<bool> {
    let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE)?;
    #[cfg(not(test))]
    let service = Some("org.freedesktop.secrets");
    #[cfg(test)]
    let name = bus.unique_name();
    #[cfg(test)]
    let service = name.as_deref();
    let call = |path: &str, interface: &str, method: &str, args: Option<&glib::Variant>| {
        bus.call_sync(
            service,
            path,
            interface,
            method,
            args,
            None,
            gio::DBusCallFlags::NONE,
            5000,
            gio::Cancellable::NONE,
        )
    };
    let results = match call(
        "/org/freedesktop/secrets",
        "org.freedesktop.Secret.Service",
        "SearchItems",
        Some(&attributes(directory)?),
    ) {
        Ok(results) => results,
        Err(error) if error.matches(gio::DBusError::ServiceUnknown) => return Ok(false),
        Err(error) => return Err(error).context("Could not check the desktop keyring"),
    };
    let (items, locked) = results
        .get::<(Vec<ObjectPath>, Vec<ObjectPath>)>()
        .context("Invalid keyring response")?;
    ensure!(
        locked.is_empty(),
        "Unlock the desktop keyring and retry removal."
    );
    for item in items {
        let response = call(item.as_str(), "org.freedesktop.Secret.Item", "Delete", None)?;
        let (prompt,) = response
            .get::<(ObjectPath,)>()
            .context("Invalid keyring response")?;
        ensure!(
            prompt.as_str() == "/",
            "The desktop keyring requires confirmation. Sign out in Nightcap and retry."
        );
    }
    Ok(true)
}

#[cfg(test)]
mod tests;
