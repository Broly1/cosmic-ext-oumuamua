// SPDX-License-Identifier: GPL-3.0-only
//! The panels holding the Oumuamua button, read from COSMIC's panel
//! settings, so the grid can open against the right one.

use cosmic::applet::cosmic_panel_config::{CosmicPanelConfig, CosmicPanelContainerConfig};

/// The panel button's app ID, as panels list it.
pub const APPLET_ID: &str = "io.github.broly1.OumuamuaApplet";

/// Where along a panel the button sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Start,
    Center,
    End,
}

/// A panel holding the Oumuamua button.
#[derive(Debug, Clone)]
pub struct ButtonPanel {
    pub config: CosmicPanelConfig,
    pub section: Section,
}

/// The panels holding the Oumuamua button, in COSMIC's order.
#[must_use]
pub fn button_panels() -> Vec<ButtonPanel> {
    let panels = CosmicPanelContainerConfig::load().unwrap_or_else(|(_, panels)| panels);
    panels
        .config_list
        .into_iter()
        .filter_map(|config| {
            let has =
                |list: Option<&Vec<String>>| list.is_some_and(|l| l.iter().any(|a| a == APPLET_ID));
            let wings = config.plugins_wings.as_ref();
            let section = if has(wings.map(|w| &w.0)) {
                Section::Start
            } else if has(config.plugins_center.as_ref()) {
                Section::Center
            } else if has(wings.map(|w| &w.1)) {
                Section::End
            } else {
                return None;
            };
            Some(ButtonPanel { config, section })
        })
        .collect()
}
