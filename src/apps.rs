// SPDX-License-Identifier: GPL-3.0-only
//! Installed applications: loading, searching and launching.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, OnceLock};

use cosmic_launch::gpu;

use cosmic::desktop::{DesktopEntryData, IconSourceExt};
use cosmic::widget::icon;

/// macOS-style app categories, mapped from freedesktop.org main/additional
/// categories in the desktop entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Category {
    Productivity,
    Utilities,
    Social,
    Creativity,
    Entertainment,
    Other,
}

impl Category {
    pub const ALL: [Category; 6] = [
        Category::Productivity,
        Category::Utilities,
        Category::Social,
        Category::Creativity,
        Category::Entertainment,
        Category::Other,
    ];

    pub fn label(self) -> String {
        match self {
            Category::Productivity => crate::fl!("category-productivity"),
            Category::Utilities => crate::fl!("category-utilities"),
            Category::Social => crate::fl!("category-social"),
            Category::Creativity => crate::fl!("category-creativity"),
            Category::Entertainment => crate::fl!("category-entertainment"),
            Category::Other => crate::fl!("category-other"),
        }
    }

    /// Checked in this order, so e.g. an `Office;Graphics` viewer counts as
    /// Productivity and `AudioVideoEditing` as Creativity, not Entertainment.
    fn from_freedesktop(cats: &[String]) -> Self {
        const RULES: &[(Category, &[&str])] = &[
            (
                Category::Productivity,
                &[
                    "Office",
                    "Finance",
                    "Calendar",
                    "ContactManagement",
                    "ProjectManagement",
                    "WordProcessor",
                    "Spreadsheet",
                    "Presentation",
                    "Dictionary",
                    "Chart",
                    "Database",
                ],
            ),
            (
                Category::Creativity,
                &[
                    "Graphics",
                    "2DGraphics",
                    "3DGraphics",
                    "RasterGraphics",
                    "VectorGraphics",
                    "Photography",
                    "Publishing",
                    "AudioVideoEditing",
                    "Art",
                    "Development",
                    "IDE",
                    "WebDevelopment",
                    "Building",
                    "Debugger",
                ],
            ),
            (
                Category::Social,
                &[
                    "Chat",
                    "InstantMessaging",
                    "IRCClient",
                    "Email",
                    "Telephony",
                    "VideoConference",
                    "News",
                    "Feed",
                    "WebBrowser",
                    "Network",
                ],
            ),
            (
                Category::Entertainment,
                &[
                    "Game",
                    "AudioVideo",
                    "Audio",
                    "Video",
                    "Player",
                    "Music",
                    "TV",
                    "Recorder",
                ],
            ),
            (
                Category::Utilities,
                &[
                    "System",
                    "Settings",
                    "Utility",
                    "Accessibility",
                    "FileManager",
                    "TerminalEmulator",
                    "Monitor",
                    "Archiving",
                    "Compression",
                    "FileTools",
                    "Security",
                    "PackageManager",
                    "HardwareSettings",
                    "Filesystem",
                    "Core",
                    "TextEditor",
                    "Calculator",
                    "Clock",
                ],
            ),
        ];
        for (cat, names) in RULES {
            if cats.iter().any(|c| names.contains(&c.as_str())) {
                return *cat;
            }
        }
        Category::Other
    }
}

#[derive(Debug, Clone)]
pub struct App {
    pub entry: DesktopEntryData,
    pub icon: icon::Handle,
    pub category: Category,
    /// Lower-cased name, used for matching.
    name_lc: String,
    /// Lower-cased id + categories, used as a weaker match.
    extra_lc: String,
    /// GPU picked in the app's menu ("Run on …"), an index into [`gpus`].
    gpu: Option<usize>,
}

impl App {
    fn new(entry: DesktopEntryData) -> Self {
        let icon = app_icon(&entry.icon);
        let category = Category::from_freedesktop(&entry.categories);
        let name_lc = entry.name.to_lowercase();
        let extra_lc = format!("{} {}", entry.id, entry.categories.join(" ")).to_lowercase();
        Self {
            entry,
            icon,
            category,
            name_lc,
            extra_lc,
            gpu: None,
        }
    }

    pub fn id(&self) -> &str {
        &self.entry.id
    }

    pub fn name(&self) -> &str {
        &self.entry.name
    }

    /// This app set to run on GPU `j` of [`gpus`] ("Run on …").
    #[must_use]
    pub fn with_gpu(&self, j: usize) -> App {
        let mut app = self.clone();
        app.gpu = Some(j);
        app
    }

    /// The GPU the app runs on unless one is picked: the other (discrete)
    /// GPU when its desktop entry asks for it (`PrefersNonDefaultGPU`).
    #[must_use]
    pub fn gpu_preference(&self) -> gpu::Preference {
        if self.entry.prefers_dgpu {
            gpu::Preference::NonDefault
        } else {
            gpu::Preference::Default
        }
    }

    /// This app set to run its desktop action `k` ("New Window" and the
    /// like) instead of its main command.
    #[must_use]
    pub fn with_action(&self, k: usize) -> Option<App> {
        let action = self.entry.desktop_actions.get(k)?;
        let mut app = self.clone();
        app.entry.exec = Some(action.exec.clone());
        Some(app)
    }

    /// Lower score = better match; `None` = no match.
    pub fn score(&self, query_lc: &str) -> Option<u32> {
        if query_lc.is_empty() {
            return Some(0);
        }
        let name = self.name_lc.as_str();
        if name.starts_with(query_lc) {
            return Some(0);
        }
        if name
            .split(|c: char| !c.is_alphanumeric())
            .any(|w| w.starts_with(query_lc))
        {
            return Some(1);
        }
        if name.contains(query_lc) {
            return Some(2);
        }
        if is_subsequence(query_lc, name) {
            return Some(3);
        }
        if self.extra_lc.contains(query_lc) {
            return Some(4);
        }
        None
    }
}

fn is_subsequence(needle: &str, hay: &str) -> bool {
    let mut it = hay.chars();
    needle.chars().all(|c| it.any(|h| h == c))
}

/// App icons already looked up, by icon theme and icon name or path. The
/// apps are read again on every open, but looking their icons up in the
/// theme took about 50 ms on a slow PC each time, and a new handle makes the
/// renderer draw the icon again. Keyed by theme so a theme change finds the
/// new icons.
static ICONS: LazyLock<Mutex<HashMap<String, icon::Handle>>> = LazyLock::new(Mutex::default);

fn app_icon(source: &cosmic::desktop::fde::IconSource) -> icon::Handle {
    use cosmic::desktop::fde::IconSource;
    let theme = cosmic::icon_theme::default();
    let key = match source {
        IconSource::Name(name) => format!("{theme}\0name\0{name}"),
        IconSource::Path(path) => format!("{theme}\0path\0{}", path.display()),
    };
    let mut icons = ICONS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    icons
        .entry(key)
        .or_insert_with(|| source.as_cosmic_icon())
        .clone()
}

fn locales() -> Vec<String> {
    let mut v = Vec::new();
    if let Ok(lang) = std::env::var("LANG") {
        let base = lang.split('.').next().unwrap_or_default().to_string();
        if let Some((short, _)) = base.split_once('_') {
            v.push(short.to_string());
        }
        v.insert(0, base);
    }
    v
}

/// Load visible applications, sorted A–Z.
#[must_use]
pub fn load() -> Vec<Arc<App>> {
    let locales = locales();
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").ok();
    let mut apps: Vec<Arc<App>> =
        cosmic::desktop::load_applications(&locales, false, desktop.as_deref())
            .filter(|d| d.exec.is_some())
            .map(|d| Arc::new(App::new(d)))
            .collect();
    apps.sort_by(|a, b| a.name_lc.cmp(&b.name_lc));
    apps.dedup_by(|a, b| a.entry.id == b.entry.id);
    apps
}

static GPUS: OnceLock<Vec<gpu::Descriptor>> = OnceLock::new();

/// The GPUs apps can be launched on, like in COSMIC's App Library. Empty
/// unless the machine has two (switcheroo-control reports a dual GPU), and
/// until [`detect_gpus`] finished.
pub fn gpus() -> &'static [gpu::Descriptor] {
    GPUS.get().map_or(&[], Vec::as_slice)
}

/// Ask switcheroo-control for the GPUs, once, at startup. Blocks, so it is
/// run on its own thread.
pub fn detect_gpus() {
    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return;
    };
    let found = rt.block_on(async {
        let conn = zbus::Connection::system().await.ok()?;
        Some(gpu::enumerate(&conn).await?.collect::<Vec<_>>())
    });
    let _ = GPUS.set(found.unwrap_or_default());
}

/// Launch an application detached from this process (double fork + setsid),
/// passing the Wayland activation token so the new window gets focus. On a
/// dual-GPU machine it runs on the GPU picked in its menu, or on the one its
/// desktop entry prefers.
pub async fn launch(app: Arc<App>, token: Option<String>) {
    let mut env = Vec::new();
    if let Some(t) = token {
        env.push(("XDG_ACTIVATION_TOKEN".to_string(), t.clone()));
        env.push(("DESKTOP_STARTUP_ID".to_string(), t));
    }
    let result = cosmic_launch::Launcher::new(&app.entry)
        .env_vars(env)
        .gpu_env(
            gpus(),
            Some(
                app.gpu
                    .map_or_else(|| app.gpu_preference(), gpu::Preference::Id),
            ),
        )
        .working_directory(app.entry.working_directory.as_deref())
        .spawn_detached(&[] as &[&str])
        .await;
    if let Err(e) = result {
        log::error!("failed to launch {}: {e:?}", app.id());
    }
}
