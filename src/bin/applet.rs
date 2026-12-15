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

use cosmic::Element;
use cosmic::app::{Core, Task};
use cosmic::iced::Subscription;
use oumuamua::config::OumuamuaConfig;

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
    Surface(cosmic::surface::Action<Message>),
}

struct Applet {
    core: Core,
    config: OumuamuaConfig,
    /// The panel this button is on (`COSMIC_PANEL_NAME`).
    panel: String,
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
        let (_, config) = OumuamuaConfig::load();
        let panel = core.applet.panel_type.to_string();
        (
            Self {
                core,
                config,
                panel,
            },
            Task::none(),
        )
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Pressed => toggle_grid(&self.panel),
            Message::Config(config) => self.config = config,
            Message::Surface(a) => return cosmic::task::message(cosmic::Action::Surface(a)),
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let btn = self
            .core
            .applet
            .icon_button_from_handle(oumuamua::launcher_icon(self.config.symbolic_icon))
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
        self.core
            .watch_config::<OumuamuaConfig>(oumuamua::config::APP_ID)
            .map(|u| Message::Config(u.config))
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
