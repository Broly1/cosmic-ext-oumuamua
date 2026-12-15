// SPDX-License-Identifier: GPL-3.0-only
//! `cosmic-ext-oumuamua-applet`: the panel button.
//!
//! Clicking it runs `cosmic-ext-oumuamua toggle --panel <panel>`, which
//! toggles the grid (single instance over D-Bus) where this panel's button
//! opens it ([`OumuamuaConfig::position_for`]): in the middle of the screen,
//! or against the panel near the button, like the Windows 11 Start menu.
//!
//! The grid is never an applet popup: a popup gets the keyboard only after a
//! click inside it, so typing wouldn't search right away. The launcher's
//! layer surface gets the keyboard as soon as it opens.
//!
//! On a panel, the button also gives the Super key to Oumuamua unless that
//! is turned off ([`oumuamua::shortcut`]).

use cosmic::Element;
use cosmic::app::{Core, Task};
use cosmic::cosmic_config;
use cosmic::iced::{Length, Subscription};
use oumuamua::config::OumuamuaConfig;
use oumuamua::shortcut::{self, CustomShortcuts};

/// Run `cosmic-ext-oumuamua` (toggles the grid) and reap it in the
/// background so no zombie processes pile up in the panel applet. `panel`
/// tells the grid which button opened it, so it opens where that button
/// opens it, and "Attach to panel" attaches only that one.
fn toggle_grid(panel: &str) {
    match std::process::Command::new("cosmic-ext-oumuamua")
        .args(["toggle", "--panel", panel])
        .spawn()
    {
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
        Err(e) => log::error!("failed to start cosmic-ext-oumuamua: {e}"),
    }
}

#[derive(Debug, Clone)]
enum Message {
    Pressed,
    Config(OumuamuaConfig),
    /// COSMIC's custom shortcuts changed.
    Shortcuts(CustomShortcuts),
    Surface(cosmic::surface::Action<Message>),
}

struct Applet {
    core: Core,
    helper: Option<cosmic_config::Config>,
    config: OumuamuaConfig,
    /// The panel this button is on (`COSMIC_PANEL_NAME`).
    panel: String,
    /// COSMIC's custom shortcuts as last seen, to notice the user taking
    /// the Super key back or giving Oumuamua a shortcut of its own.
    shortcuts: Option<CustomShortcuts>,
}

impl cosmic::Application for Applet {
    type Executor = cosmic::SingleThreadExecutor;
    type Flags = ();
    type Message = Message;
    const APP_ID: &'static str = oumuamua::panels::APPLET_ID;

    fn core(&self) -> &Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut Core {
        &mut self.core
    }

    fn init(core: Core, (): ()) -> (Self, Task<Message>) {
        let (helper, config) = OumuamuaConfig::load();
        let panel = core.applet.panel_type.to_string();
        // on a panel, the button takes the Super key unless turned off
        let super_key = config.super_key;
        std::thread::spawn(move || shortcut::sync(super_key));
        (
            Self {
                core,
                helper,
                config,
                panel,
                shortcuts: None,
            },
            Task::none(),
        )
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Pressed => toggle_grid(&self.panel),
            Message::Config(config) => {
                if config.super_key != self.config.super_key {
                    shortcut::sync(config.super_key);
                }
                self.config = config;
            }
            Message::Shortcuts(now) => {
                if let Some(before) = self.shortcuts.as_ref()
                    && self.config.super_key
                {
                    // a new shortcut for Oumuamua, or Super taken back in
                    // COSMIC Settings: Super goes back to COSMIC Launcher
                    let new_shortcut = shortcut::other_shortcuts(&now.custom)
                        .difference(&shortcut::other_shortcuts(&before.custom))
                        .next()
                        .is_some();
                    let super_removed = shortcut::super_opens_oumuamua(&before.custom)
                        && !shortcut::super_opens_oumuamua(&now.custom);
                    if new_shortcut || super_removed {
                        self.config.save_super_key(self.helper.as_ref(), false);
                    }
                }
                self.shortcuts = Some(now);
            }
            Message::Surface(a) => return cosmic::task::message(cosmic::Action::Surface(a)),
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        // `icon_button_from_handle`, plus the panel's text color on the app's
        // own single-color icon (the theme-style icons keep their colors)
        let applet = &self.core.applet;
        let (w, h) = applet.suggested_size(false);
        let mut icon = cosmic::widget::icon(oumuamua::launcher_icon(
            self.config.symbolic_icon,
            self.config.round_icon,
        ))
        .width(Length::Fixed(f32::from(w)))
        .height(Length::Fixed(f32::from(h)));
        if !self.config.symbolic_icon {
            icon = icon.class(oumuamua::tint());
        }
        let btn = applet
            .button_from_element(icon, false)
            .on_press(Message::Pressed);
        Element::from(self.core.applet.applet_tooltip::<Message>(
            btn,
            oumuamua::fl!("applications"),
            false,
            Message::Surface,
            None,
        ))
    }

    fn view_window(&self, _id: cosmic::iced::window::Id) -> Element<'_, Message> {
        "".into()
    }

    fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            self.core
                .watch_config::<OumuamuaConfig>(oumuamua::config::APP_ID)
                .map(|u| Message::Config(u.config)),
            self.core
                .watch_config::<CustomShortcuts>(shortcut::SHORTCUTS_ID)
                .map(|u| Message::Shortcuts(u.config)),
        ])
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(cosmic::applet::style())
    }
}

fn main() -> cosmic::iced::Result {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    oumuamua::i18n::init_from_desktop();
    cosmic::applet::run::<Applet>(())
}
