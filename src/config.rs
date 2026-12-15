// SPDX-License-Identifier: GPL-3.0-only
//! Settings shared by the centered launcher and the panel applet.
//!
//! Stored with cosmic-config under `~/.config/cosmic/<APP_ID>/v1/`, so both
//! processes see changes live (the applet watches it to switch modes).

use std::collections::{BTreeMap, BTreeSet};

use cosmic::cosmic_config::{self, CosmicConfigEntry, cosmic_config_derive::CosmicConfigEntry};
use serde::{Deserialize, Serialize};

pub const APP_ID: &str = "io.github.broly1.Oumuamua";

/// Where the grid opens.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Position {
    /// Always in the middle of the screen, wherever the panel is (default).
    #[default]
    Centered,
    /// As a popup attached to the panel button, like the Windows 11 menu.
    Panel,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, CosmicConfigEntry)]
#[version = 1]
pub struct OumuamuaConfig {
    /// Where the grid opens from panels that have no choice of their own in
    /// [`Self::panel_positions`].
    pub position: Position,
    /// The choice made from each panel's button, by panel name
    /// (`COSMIC_PANEL_NAME`: "Panel", "Dock", …), so a button on the top
    /// panel and one on the dock can open the grid differently.
    pub panel_positions: BTreeMap<String, Position>,
    /// Icons per row.
    pub columns: u16,
    /// Rows visible at once (the rest scrolls).
    pub rows: u16,
    pub icon_size: u16,
    /// Font size of the app names, in pixels; every other text in the menu
    /// follows in proportion.
    pub font_size: u16,
    /// Use the monochrome (theme-tinted) panel icon instead of the colored one.
    pub symbolic_icon: bool,
    /// Draw the app's own panel icon on a round tile instead of a rounded
    /// square.
    pub round_icon: bool,
    /// Desktop-entry IDs of recently launched apps, most recent first.
    pub recent: Vec<String>,
    /// Mark newly installed apps, and the categories they went to, with a
    /// green dot, like Plasma's "Highlight newly installed applications".
    pub highlight_new_apps: bool,
    /// Desktop-entry IDs of the apps installed when the grid last opened;
    /// empty until the first open, which marks nothing as new.
    pub known_apps: Vec<String>,
    /// Newly installed apps not opened yet, with when they were first seen
    /// (Unix time in seconds). They stay new for [`NEW_APP_SECS`].
    pub new_apps: BTreeMap<String, u64>,
    /// Apps uninstalled less than [`NEW_APP_SECS`] ago, with when they were
    /// last seen, so reinstalling one doesn't mark it as new.
    pub removed_apps: BTreeMap<String, u64>,
    /// Open the grid with the Super key instead of COSMIC Launcher, which
    /// then stays on Super+/ (see [`crate::shortcut`]).
    pub super_key: bool,
}

/// How long a newly installed app stays marked, like Plasma: 3 days.
pub const NEW_APP_SECS: u64 = 3 * 24 * 60 * 60;

const MAX_RECENT: usize = 24;

/// The font sizes offered in the menu, like the spin buttons in COSMIC
/// Settings.
pub const MIN_FONT_SIZE: u16 = 9;
pub const MAX_FONT_SIZE: u16 = 20;
pub const DEFAULT_FONT_SIZE: u16 = 13;

impl Default for OumuamuaConfig {
    fn default() -> Self {
        Self {
            position: Position::Centered,
            panel_positions: BTreeMap::new(),
            columns: 5,
            rows: 4,
            icon_size: 52,
            font_size: DEFAULT_FONT_SIZE,
            symbolic_icon: false,
            round_icon: false,
            recent: Vec::new(),
            highlight_new_apps: true,
            known_apps: Vec::new(),
            new_apps: BTreeMap::new(),
            removed_apps: BTreeMap::new(),
            super_key: true,
        }
    }
}

impl OumuamuaConfig {
    #[must_use]
    pub fn helper() -> Option<cosmic_config::Config> {
        cosmic_config::Config::new(APP_ID, Self::VERSION).ok()
    }

    #[must_use]
    pub fn load() -> (Option<cosmic_config::Config>, Self) {
        let helper = Self::helper();
        let config = helper
            .as_ref()
            .map(|h| {
                Self::get_entry(h).unwrap_or_else(|(errs, cfg)| {
                    for e in errs {
                        log::warn!("config: {e:?}");
                    }
                    cfg
                })
            })
            .unwrap_or_default();
        (helper, config)
    }

    /// Move `id` to the front of the recently-used list and save it.
    pub fn record_launch(&mut self, helper: Option<&cosmic_config::Config>, id: &str) {
        let mut recent = self.recent.clone();
        recent.retain(|r| r != id);
        recent.insert(0, id.to_string());
        recent.truncate(MAX_RECENT);
        self.save_recent(helper, recent);
    }

    pub fn clear_recent(&mut self, helper: Option<&cosmic_config::Config>) {
        self.save_recent(helper, Vec::new());
    }

    fn save_recent(&mut self, helper: Option<&cosmic_config::Config>, recent: Vec<String>) {
        if let Some(h) = helper
            && let Err(e) = self.set_recent(h, recent.clone())
        {
            log::error!("failed to save recent apps: {e:?}");
        }
        self.recent = recent;
    }

    pub fn toggle_symbolic_icon(&mut self, helper: Option<&cosmic_config::Config>) {
        let v = !self.symbolic_icon;
        if let Some(h) = helper
            && let Err(e) = self.set_symbolic_icon(h, v)
        {
            log::error!("failed to save icon style: {e:?}");
        }
        self.symbolic_icon = v;
    }

    pub fn toggle_round_icon(&mut self, helper: Option<&cosmic_config::Config>) {
        let v = !self.round_icon;
        if let Some(h) = helper
            && let Err(e) = self.set_round_icon(h, v)
        {
            log::error!("failed to save icon shape: {e:?}");
        }
        self.round_icon = v;
    }

    /// The font size one step larger (`step` > 0) or smaller, kept within
    /// [`MIN_FONT_SIZE`]..=[`MAX_FONT_SIZE`].
    pub fn step_font_size(&mut self, helper: Option<&cosmic_config::Config>, step: i32) {
        let v = self
            .font_size
            .saturating_add_signed(step.signum() as i16)
            .clamp(MIN_FONT_SIZE, MAX_FONT_SIZE);
        if let Some(h) = helper
            && let Err(e) = self.set_font_size(h, v)
        {
            log::error!("failed to save font size: {e:?}");
        }
        self.font_size = v;
    }

    /// Where the grid opens from the button on panel `panel`.
    #[must_use]
    pub fn position_for(&self, panel: &str) -> Position {
        self.panel_positions
            .get(panel)
            .copied()
            .unwrap_or(self.position)
    }

    /// Save where the grid opens from the button on panel `panel`, or from
    /// every panel when `panel` is `None` (the grid was opened some other
    /// way, such as a keyboard shortcut).
    pub fn save_position(
        &mut self,
        helper: Option<&cosmic_config::Config>,
        panel: Option<&str>,
        position: Position,
    ) {
        let mut panels = self.panel_positions.clone();
        match panel {
            Some(p) => {
                panels.insert(p.to_string(), position);
            }
            None => {
                panels.clear();
                if let Some(h) = helper
                    && let Err(e) = self.set_position(h, position)
                {
                    log::error!("failed to save position: {e:?}");
                }
                self.position = position;
            }
        }
        if let Some(h) = helper
            && let Err(e) = self.set_panel_positions(h, panels.clone())
        {
            log::error!("failed to save position: {e:?}");
        }
        self.panel_positions = panels;
    }

    /// Open the grid with the Super key or not, and make COSMIC's shortcuts
    /// match.
    pub fn save_super_key(&mut self, helper: Option<&cosmic_config::Config>, v: bool) {
        if let Some(h) = helper
            && let Err(e) = self.set_super_key(h, v)
        {
            log::error!("failed to save the Super key setting: {e:?}");
        }
        self.super_key = v;
        crate::shortcut::sync(v);
    }

    pub fn toggle_highlight_new_apps(&mut self, helper: Option<&cosmic_config::Config>) {
        let v = !self.highlight_new_apps;
        if let Some(h) = helper
            && let Err(e) = self.set_highlight_new_apps(h, v)
        {
            log::error!("failed to save new app highlighting: {e:?}");
        }
        self.highlight_new_apps = v;
    }

    /// Note which apps are installed (`installed`, desktop-entry IDs) at
    /// `now` (Unix seconds), like Plasma does: an app that wasn't installed
    /// last time becomes new, unless this is the first look or it was
    /// uninstalled only recently; marks and uninstalled apps are forgotten
    /// after [`NEW_APP_SECS`]. Kept up to date even with highlighting off,
    /// so turning it on doesn't mark everything installed meanwhile.
    pub fn track_apps<'a>(
        &mut self,
        helper: Option<&cosmic_config::Config>,
        installed: impl IntoIterator<Item = &'a str>,
        now: u64,
    ) {
        let installed: BTreeSet<&str> = installed.into_iter().collect();
        let first_look = self.known_apps.is_empty();
        let mut new_apps = self.new_apps.clone();
        let mut removed = self.removed_apps.clone();
        for id in &self.known_apps {
            if !installed.contains(id.as_str()) {
                removed.entry(id.clone()).or_insert(now);
            }
        }
        for &id in &installed {
            if !first_look && !self.known_apps.iter().any(|k| k == id) && !removed.contains_key(id)
            {
                new_apps.entry(id.to_string()).or_insert(now);
            }
            removed.remove(id);
        }
        new_apps.retain(|_, seen| now.saturating_sub(*seen) < NEW_APP_SECS);
        removed.retain(|_, seen| now.saturating_sub(*seen) < NEW_APP_SECS);
        let known: Vec<String> = installed.iter().map(|id| (*id).to_string()).collect();

        if let Some(h) = helper {
            let saved = [
                (known != self.known_apps)
                    .then(|| self.set_known_apps(h, known.clone()))
                    .transpose(),
                (new_apps != self.new_apps)
                    .then(|| self.set_new_apps(h, new_apps.clone()))
                    .transpose(),
                (removed != self.removed_apps)
                    .then(|| self.set_removed_apps(h, removed.clone()))
                    .transpose(),
            ];
            for e in saved.into_iter().filter_map(Result::err) {
                log::error!("failed to save installed apps: {e:?}");
            }
        }
        self.known_apps = known;
        self.new_apps = new_apps;
        self.removed_apps = removed;
    }

    /// App `id` was opened: it's no longer new.
    pub fn opened_app(&mut self, helper: Option<&cosmic_config::Config>, id: &str) {
        if !self.new_apps.contains_key(id) {
            return;
        }
        let mut new_apps = self.new_apps.clone();
        new_apps.remove(id);
        // the setter saves only a value that differs from the field
        if let Some(h) = helper
            && let Err(e) = self.set_new_apps(h, new_apps.clone())
        {
            log::error!("failed to save new apps: {e:?}");
        }
        self.new_apps = new_apps;
    }
}

/// Now, in Unix seconds.
#[must_use]
pub fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: u64 = 24 * 60 * 60;

    fn track(c: &mut OumuamuaConfig, apps: &[&str], now: u64) {
        c.track_apps(None, apps.iter().copied(), now);
    }

    #[test]
    fn first_look_marks_nothing() {
        let mut c = OumuamuaConfig::default();
        track(&mut c, &["a", "b"], 100);
        assert!(c.new_apps.is_empty());
        assert_eq!(c.known_apps, ["a", "b"]);
    }

    #[test]
    fn new_app_is_marked_for_three_days() {
        let mut c = OumuamuaConfig::default();
        track(&mut c, &["a"], 0);
        track(&mut c, &["a", "b"], DAY);
        assert_eq!(c.new_apps.get("b"), Some(&DAY));
        // first-seen time doesn't move on later opens
        track(&mut c, &["a", "b"], 2 * DAY);
        assert_eq!(c.new_apps.get("b"), Some(&DAY));
        track(&mut c, &["a", "b"], 4 * DAY - 1);
        assert!(c.new_apps.contains_key("b"));
        track(&mut c, &["a", "b"], 4 * DAY);
        assert!(c.new_apps.is_empty());
    }

    #[test]
    fn opening_clears_the_mark() {
        let mut c = OumuamuaConfig::default();
        track(&mut c, &["a"], 0);
        track(&mut c, &["a", "b"], 1);
        c.opened_app(None, "b");
        assert!(c.new_apps.is_empty());
        track(&mut c, &["a", "b"], 2);
        assert!(c.new_apps.is_empty());
    }

    #[test]
    fn reinstalling_soon_isnt_new_but_later_is() {
        let mut c = OumuamuaConfig::default();
        track(&mut c, &["a", "b"], 0);
        track(&mut c, &["a"], DAY);
        assert_eq!(c.removed_apps.get("b"), Some(&DAY));
        track(&mut c, &["a", "b"], 2 * DAY);
        assert!(c.new_apps.is_empty());
        assert!(c.removed_apps.is_empty());
        track(&mut c, &["a"], 3 * DAY);
        track(&mut c, &["a"], 7 * DAY);
        assert!(c.removed_apps.is_empty());
        track(&mut c, &["a", "b"], 8 * DAY);
        assert!(c.new_apps.contains_key("b"));
    }

    #[test]
    fn new_app_uninstalled_and_back_keeps_its_first_seen() {
        let mut c = OumuamuaConfig::default();
        track(&mut c, &["a"], 0);
        track(&mut c, &["a", "b"], DAY);
        track(&mut c, &["a"], 2 * DAY);
        track(&mut c, &["a", "b"], 2 * DAY + 1);
        assert_eq!(c.new_apps.get("b"), Some(&DAY));
    }
}
