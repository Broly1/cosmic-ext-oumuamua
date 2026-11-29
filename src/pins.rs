// SPDX-License-Identifier: GPL-3.0-only
//! Apps pinned to COSMIC's app tray (the `CosmicAppList` applet).
//!
//! The panel and the dock show the same favorites list, so pinning an app
//! adds it to both, like "Pin to App Tray" in COSMIC's App Library. The list
//! is written through cosmic-config, and the applet picks up the change live.

use cosmic::cosmic_config::{Config, ConfigGet, ConfigSet};

const APP_LIST: &str = "com.system76.CosmicAppList";
const APP_LIST_VERSION: u64 = 1;
const FAVORITES: &str = "favorites";

fn config() -> Option<Config> {
    Config::new(APP_LIST, APP_LIST_VERSION)
        .map_err(|e| log::error!("app tray config: {e}"))
        .ok()
}

/// The pinned app ids, in app tray order.
#[must_use]
pub fn favorites() -> Vec<String> {
    config()
        .and_then(|c| c.get::<Vec<String>>(FAVORITES).ok())
        .unwrap_or_default()
}

/// Pin `id` to the app tray, or unpin it if it is already there.
pub fn toggle(id: &str) {
    let Some(config) = config() else { return };
    let mut favorites = config.get::<Vec<String>>(FAVORITES).unwrap_or_default();
    if let Some(pos) = favorites.iter().position(|f| f == id) {
        favorites.remove(pos);
    } else {
        favorites.push(id.to_string());
    }
    if let Err(e) = config.set(FAVORITES, favorites) {
        log::error!("failed to update the app tray: {e}");
    }
}
