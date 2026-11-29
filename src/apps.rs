// SPDX-License-Identifier: GPL-3.0-only
//! Installed applications: loading, searching and launching.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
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
    /// The icon for the grid's tiles: drawn ahead of time at the tile's
    /// size once [`draw_tiles`] has run, else the same as `icon`.
    pub tile_icon: icon::Handle,
    pub category: Category,
    /// Lower-cased name, used for matching.
    name_lc: String,
    /// Lower-cased id + categories, used as a weaker match.
    extra_lc: String,
    /// GPU picked in the app's menu ("Run on …"), an index into [`gpus`].
    gpu: Option<usize>,
}

impl App {
    fn new(entry: DesktopEntryData, tile_px: Option<u32>) -> Self {
        let (icon, tile_icon) = app_icon(&entry.icon, tile_px);
        let category = Category::from_freedesktop(&entry.categories);
        let name_lc = entry.name.to_lowercase();
        let extra_lc = format!("{} {}", entry.id, entry.categories.join(" ")).to_lowercase();
        Self {
            entry,
            icon,
            tile_icon,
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
static ICONS: LazyLock<Mutex<HashMap<String, CachedIcon>>> = LazyLock::new(Mutex::default);

struct CachedIcon {
    handle: icon::Handle,
    /// The icon drawn at a tile's size in physical pixels.
    tile: Option<(u32, icon::Handle)>,
}

fn icons() -> std::sync::MutexGuard<'static, HashMap<String, CachedIcon>> {
    ICONS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn icon_key(source: &cosmic::desktop::fde::IconSource) -> String {
    use cosmic::desktop::fde::IconSource;
    let theme = cosmic::icon_theme::default();
    match source {
        IconSource::Name(name) => format!("{theme}\0name\0{name}"),
        IconSource::Path(path) => format!("{theme}\0path\0{}", path.display()),
    }
}

/// The app's icon and its tile icon: the one drawn at `tile_px` when there
/// is one, else the icon itself.
fn app_icon(
    source: &cosmic::desktop::fde::IconSource,
    tile_px: Option<u32>,
) -> (icon::Handle, icon::Handle) {
    let key = icon_key(source);
    if let Some(cached) = icons().get(&key) {
        let tile = match &cached.tile {
            Some((px, tile)) if Some(*px) == tile_px => tile.clone(),
            _ => cached.handle.clone(),
        };
        return (cached.handle.clone(), tile);
    }
    let handle = source.as_cosmic_icon();
    // A missing icon shows a placeholder, which isn't kept: an app's icon
    // can be installed after its desktop entry, and then shows on the next
    // open.
    if icon_exists(source) {
        icons().insert(
            key,
            CachedIcon {
                handle: handle.clone(),
                tile: None,
            },
        );
    }
    (handle.clone(), handle)
}

fn icon_exists(source: &cosmic::desktop::fde::IconSource) -> bool {
    use cosmic::desktop::fde::IconSource;
    match source {
        IconSource::Name(name) => icon::from_name(name.as_str())
            .prefer_svg(true)
            .size(128)
            .fallback(None)
            .path()
            .is_some(),
        IconSource::Path(path) => path.exists(),
    }
}

/// Draw the SVG app icons at the grid's tile size, `px` physical pixels, on
/// a thread of its own, for the next opens. The renderer keeps the pixels
/// it draws only as long as the grid's surface, which is made again on
/// every open, so every open read and drew every SVG icon again (about
/// 30 ms on a slow PC). Ready-made pixels only need copying to the GPU.
/// Drawn like the renderer does, so the icons look the same.
fn draw_tiles(apps: &[Arc<App>], px: u32) {
    static DRAWING: AtomicBool = AtomicBool::new(false);
    let todo: Vec<(String, icon::Handle)> = {
        let icons = icons();
        apps.iter()
            .filter_map(|a| {
                let key = icon_key(&a.entry.icon);
                let cached = icons.get(&key)?;
                let ready = cached.tile.as_ref().is_some_and(|(p, _)| *p == px);
                let svg = matches!(cached.handle.data, icon::Data::Svg(_));
                (svg && !ready).then(|| (key, cached.handle.clone()))
            })
            .collect()
    };
    if todo.is_empty() || DRAWING.swap(true, Ordering::AcqRel) {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("oumuamua-icons".into())
        .spawn(move || {
            let mut fonts = resvg::usvg::fontdb::Database::new();
            fonts.load_system_fonts();
            let fonts = Arc::new(fonts);
            for (key, handle) in todo {
                // SVG drawing can panic on a broken file; that icon then
                // stays an SVG, like the renderer leaves it out.
                let tile = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    draw_svg(&handle, px, &fonts)
                }))
                .ok()
                .flatten();
                if let Some(tile) = tile
                    && let Some(cached) = icons().get_mut(&key)
                {
                    cached.tile = Some((px, tile));
                }
            }
            DRAWING.store(false, Ordering::Release);
        });
    if spawned.is_err() {
        DRAWING.store(false, Ordering::Release);
    }
}

/// `handle`'s SVG drawn at `px` × `px` the way libcosmic's renderer draws
/// it (iced's `wgpu/src/image/vector.rs`): scaled to fit, premultiplied
/// pixels.
fn draw_svg(
    handle: &icon::Handle,
    px: u32,
    fonts: &Arc<resvg::usvg::fontdb::Database>,
) -> Option<icon::Handle> {
    use cosmic::iced::advanced::svg::Data;
    use resvg::{tiny_skia, usvg};
    let icon::Data::Svg(svg) = &handle.data else {
        return None;
    };
    let options = usvg::Options {
        fontdb: fonts.clone(),
        ..usvg::Options::default()
    };
    let tree = match svg.data() {
        // Only a plain file of reasonable size: any desktop entry, even a
        // user's own, can name the icon file, and reading a FIFO would block
        // this thread for good.
        Data::Path(path)
            if !std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() <= 4 << 20) =>
        {
            return None;
        }
        Data::Path(path) => {
            usvg::Tree::from_str(&std::fs::read_to_string(path).ok()?, &options).ok()?
        }
        Data::Bytes(bytes) => usvg::Tree::from_data(bytes, &options).ok()?,
    };
    let mut pixmap = tiny_skia::Pixmap::new(px, px)?;
    let size = tree.size().to_int_size();
    let target = size.scale_to_height(px)?;
    let transform = tiny_skia::Transform::from_scale(
        target.width() as f32 / size.width() as f32,
        target.height() as f32 / size.height() as f32,
    );
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    Some(icon::from_raster_pixels(px, px, pixmap.take()))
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

/// Load visible applications, sorted A–Z. With `tile_px`, the grid's tile
/// size in physical pixels, their icons are also drawn at that size for
/// the next opens.
#[must_use]
pub fn load(tile_px: Option<u32>) -> Vec<Arc<App>> {
    let locales = locales();
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").ok();
    let mut apps: Vec<Arc<App>> =
        cosmic::desktop::load_applications(&locales, false, desktop.as_deref())
            .filter(|d| d.exec.is_some())
            .map(|d| Arc::new(App::new(d, tile_px)))
            .collect();
    apps.sort_by(|a, b| a.name_lc.cmp(&b.name_lc));
    apps.dedup_by(|a, b| a.entry.id == b.entry.id);
    if let Some(px) = tile_px {
        draw_tiles(&apps, px);
    }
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
