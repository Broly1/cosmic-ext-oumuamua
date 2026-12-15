// SPDX-License-Identifier: GPL-3.0-only
//! The Super key, kept with COSMIC's own custom shortcuts
//! (`com.system76.CosmicSettings.Shortcuts/v1/custom`).
//!
//! By default Super opens the grid instead of COSMIC Launcher, which stays on
//! Super+/. Turning [`OumuamuaConfig::super_key`] off, or giving Oumuamua a
//! shortcut of its own in COSMIC Settings, hands Super back to COSMIC
//! Launcher. A Super binding the user made for something else is never
//! touched.
//!
//! The binding runs [`COMMAND`]: `cosmic-ext-oumuamua super` fails when no
//! panel holds the Oumuamua button, and the shell runs COSMIC Launcher
//! instead, which it also does once Oumuamua is uninstalled. COSMIC has no
//! hook for either, so Super never ends up doing nothing.
//!
//! [`OumuamuaConfig::super_key`]: crate::config::OumuamuaConfig::super_key

use std::collections::BTreeSet;

use cosmic::cosmic_config::{
    self, ConfigGet, ConfigSet, CosmicConfigEntry, cosmic_config_derive::CosmicConfigEntry,
};
use cosmic_settings_config::shortcuts::{Action, Binding, Modifiers, Shortcuts};

/// What Super runs.
pub const COMMAND: &str = "cosmic-ext-oumuamua super || cosmic-launcher";

const CUSTOM: &str = "custom";

/// COSMIC's shortcut settings.
pub const SHORTCUTS_ID: &str = "com.system76.CosmicSettings.Shortcuts";

/// The user's custom shortcuts, to watch with cosmic-config. Read with
/// libcosmic's cosmic-config: `cosmic_settings_config`'s own is another
/// version of it.
#[derive(Debug, Clone, Default, PartialEq, CosmicConfigEntry)]
#[version = 1]
pub struct CustomShortcuts {
    pub custom: Shortcuts,
}

/// Super pressed and released on its own.
#[must_use]
pub fn super_key() -> Binding {
    Binding::new(Modifiers::new().logo(), None)
}

/// Whether `action` opens Oumuamua.
#[must_use]
pub fn opens_oumuamua(action: &Action) -> bool {
    matches!(action, Action::Spawn(command)
        if command.split_whitespace().next() == Some("cosmic-ext-oumuamua"))
}

/// Whether Super opens Oumuamua in `custom`.
#[must_use]
pub fn super_opens_oumuamua(custom: &Shortcuts) -> bool {
    custom.0.get(&super_key()).is_some_and(opens_oumuamua)
}

/// The user's other shortcuts opening Oumuamua, as text so they can be
/// compared.
#[must_use]
pub fn other_shortcuts(custom: &Shortcuts) -> BTreeSet<String> {
    custom
        .0
        .iter()
        .filter(|(binding, action)| !binding.is_super() && opens_oumuamua(action))
        .map(|(binding, _)| binding.to_string())
        .collect()
}

/// `custom` with Super opening Oumuamua if `enabled`, or given back to
/// COSMIC Launcher if not. `None` when nothing changes.
#[must_use]
pub fn with_super_key(custom: &Shortcuts, enabled: bool) -> Option<Shortcuts> {
    let key = super_key();
    let current = custom.0.get(&key);
    let mut new = custom.clone();
    match current {
        // free, or ours from an older version or the README
        None if enabled => {
            new.0.insert(key, Action::Spawn(COMMAND.to_string()));
        }
        Some(action) if enabled && opens_oumuamua(action) => {
            if *action == Action::Spawn(COMMAND.to_string()) {
                return None;
            }
            new.0.insert(key, Action::Spawn(COMMAND.to_string()));
        }
        Some(action) if !enabled && opens_oumuamua(action) => {
            new.0.remove(&key);
        }
        // the user's own binding, or nothing to remove
        _ => return None,
    }
    Some(new)
}

/// Make COSMIC's custom shortcuts match `enabled` (see [`with_super_key`]).
pub fn sync(enabled: bool) {
    let Ok(context) = cosmic_config::Config::new(SHORTCUTS_ID, CustomShortcuts::VERSION) else {
        return;
    };
    let custom = match context.get::<Shortcuts>(CUSTOM) {
        Ok(custom) => custom,
        Err(e) if !e.is_err() => Shortcuts::default(),
        // unreadable: never write over the user's shortcuts
        Err(e) => {
            log::error!("failed to read custom shortcuts: {e:?}");
            return;
        }
    };
    if let Some(new) = with_super_key(&custom, enabled)
        && let Err(e) = context.set(CUSTOM, new)
    {
        log::error!("failed to save the Super key shortcut: {e:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn binding(keys: &str) -> Binding {
        Binding::from_str_partial(keys).unwrap()
    }

    fn spawn(command: &str) -> Action {
        Action::Spawn(command.to_string())
    }

    #[test]
    fn takes_a_free_super_key() {
        let new = with_super_key(&Shortcuts::default(), true).unwrap();
        assert_eq!(new.0.get(&super_key()), Some(&spawn(COMMAND)));
    }

    #[test]
    fn updates_an_older_binding_of_ours() {
        let custom = Shortcuts([(super_key(), spawn("cosmic-ext-oumuamua"))].into());
        let new = with_super_key(&custom, true).unwrap();
        assert_eq!(new.0.get(&super_key()), Some(&spawn(COMMAND)));
        assert!(with_super_key(&new, true).is_none());
    }

    #[test]
    fn never_takes_the_users_own_super_binding() {
        let custom = Shortcuts([(super_key(), spawn("my-menu"))].into());
        assert!(with_super_key(&custom, true).is_none());
        assert!(with_super_key(&custom, false).is_none());
        let custom = Shortcuts([(super_key(), Action::Disable)].into());
        assert!(with_super_key(&custom, true).is_none());
    }

    #[test]
    fn gives_super_back_and_keeps_the_rest() {
        let other = binding("Super+b");
        let custom = Shortcuts(
            [
                (super_key(), spawn(COMMAND)),
                (other.clone(), spawn("firefox")),
            ]
            .into(),
        );
        let new = with_super_key(&custom, false).unwrap();
        assert!(!new.0.contains_key(&super_key()));
        assert_eq!(new.0.get(&other), Some(&spawn("firefox")));
    }

    #[test]
    fn finds_other_shortcuts_opening_oumuamua() {
        let custom = Shortcuts(
            [
                (super_key(), spawn(COMMAND)),
                (binding("Alt+space"), spawn("cosmic-ext-oumuamua")),
                (binding("Super+b"), spawn("firefox")),
            ]
            .into(),
        );
        assert_eq!(other_shortcuts(&custom).len(), 1);
        assert!(super_opens_oumuamua(&custom));
    }
}
