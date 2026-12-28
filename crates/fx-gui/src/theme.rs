//! The themes of `egui_theme` plus fx's extra colors and user TOML files, list text styles and fonts.
//! Colors are functions because they follow the active theme.

use eframe::egui::{self, Color32, FontId, TextStyle};
use egui_theme::theme as design;
pub use egui_theme::theme::{Base, Colors, Palette};
use fx_app::{AgeBucket, DEFAULT_THEME, GroupColor, Settings};
use serde::Deserialize;
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock, RwLock};

/// Declares `Extras` (fx's colors on top of a design system palette) and `ColorsFile` (every color a
/// theme file may set, as optional hex strings).
macro_rules! theme_colors {
    ([$($p:ident),*], [$($e:ident),*]) => {
        #[derive(Clone, Copy, Debug)]
        pub struct Extras {
            $(pub $e: Color32),*
        }

        #[derive(Deserialize)]
        struct ColorsFile {
            $($p: Option<String>,)*
            $($e: Option<String>),*
        }

        impl Extras {
            const BLANK: Extras = Extras { $($e: Color32::BLACK),* };
        }

        impl ColorsFile {
            /// Puts the file's colors over the given ones; a malformed color is an error.
            fn overlay(&self, palette: &mut Palette, extras: &mut Extras) -> Result<(), String> {
                $(set(&mut palette.$p, stringify!($p), self.$p.as_deref())?;)*
                $(set(&mut extras.$e, stringify!($e), self.$e.as_deref())?;)*
                Ok(())
            }
        }
    };
}
theme_colors!(
    [
        bg,
        panel,
        panel_hi,
        border,
        text,
        dim,
        accent,
        error,
        faint,
        separator,
        selection_bg,
        selection_text
    ],
    [
        header_text,
        selected,
        age_minutes,
        age_hours,
        age_days,
        age_weeks,
        age_months,
        age_years
    ]
);

impl ColorsFile {
    /// Side bar rows are selected like everything else, unless the file says otherwise.
    fn default_selected(&self, palette: &Palette, extras: &mut Extras) {
        if self.selected.is_none() {
            extras.selected = palette.selection_bg;
        }
    }
}

fn set(slot: &mut Color32, key: &str, hex: Option<&str>) -> Result<(), String> {
    let Some(hex) = hex else { return Ok(()) };
    *slot = parse_hex(hex).ok_or_else(|| format!("invalid color for {key}: {hex}"))?;
    Ok(())
}

fn parse_hex(s: &str) -> Option<Color32> {
    let h = s.trim().trim_start_matches('#');
    if h.len() != 6 || !h.is_ascii() {
        return None;
    }
    u32::from_str_radix(h, 16).ok().map(rgb)
}

#[derive(Clone, Debug)]
pub struct Theme {
    pub id: String,
    pub name: String,
    pub base: Base,
    pub palette: Palette,
    pub extras: Extras,
}

impl Theme {
    fn design(&self) -> design::Theme {
        design::Theme {
            id: self.id.clone(),
            name: self.name.clone(),
            base: self.base,
            palette: self.palette,
        }
    }
}

#[derive(Deserialize)]
struct ThemeFile {
    name: String,
    base: Base,
    #[serde(flatten)]
    colors: ColorsFile,
}

fn parse_theme(
    id: &str,
    text: &str,
    fallback: impl Fn(Base) -> (Palette, Extras),
) -> Result<Theme, String> {
    let file: ThemeFile = toml::from_str(text).map_err(|e| e.to_string())?;
    let (mut palette, mut extras) = fallback(file.base);
    file.colors.overlay(&mut palette, &mut extras)?;
    file.colors.default_selected(&palette, &mut extras);
    Ok(Theme {
        id: id.to_owned(),
        name: file.name,
        base: file.base,
        palette,
        extras,
    })
}

/// Pairs each id with fx's extra colors in `themes/<id>.toml`.
macro_rules! builtin_themes {
    ($($id:literal),* $(,)?) => {
        &[$(($id, include_str!(concat!("../themes/", $id, ".toml")))),*]
    };
}

/// The design system's `dark` and `light` carry the `egui-` prefix here: in fx's settings the
/// bare ids are the legacy names of the Nord themes.
const OWN_PREFIX: &str = "egui-";

const BUILTIN: &[(&str, &str)] = builtin_themes![
    "egui-dark",
    "egui-light",
    "nord-dark",
    "nord-light",
    "solarized-dark",
    "solarized-light",
    "dracula",
    "gruvbox-dark",
    "high-contrast",
    "vscode-dark",
    "vscode-light",
    "one-dark",
    "one-light",
    "github-dark",
    "github-light",
    "monokai",
    "tokyo-night",
    "catppuccin-mocha",
    "catppuccin-latte",
    "night-owl",
    "cobalt2",
    "synthwave-84",
    "palenight",
    "ayu-mirage",
    "rose-pine",
    "rose-pine-dawn",
    "everforest-dark",
    "kanagawa",
    "gruvbox-light",
];

fn builtin(id: &str, extra_colors: &str) -> Theme {
    let design_id = id.strip_prefix(OWN_PREFIX).unwrap_or(id);
    let design::Theme {
        name,
        base,
        mut palette,
        ..
    } = design::find(design_id);
    let mut extras = Extras::BLANK;
    toml::from_str::<ColorsFile>(extra_colors)
        .map_err(|e| e.to_string())
        .and_then(|file| {
            file.overlay(&mut palette, &mut extras)?;
            file.default_selected(&palette, &mut extras);
            Ok(())
        })
        .expect("built-in theme is valid");
    Theme {
        id: id.to_owned(),
        name,
        base,
        palette,
        extras,
    }
}

fn builtins() -> Vec<Arc<Theme>> {
    BUILTIN
        .iter()
        .map(|(id, extra_colors)| Arc::new(builtin(id, extra_colors)))
        .collect()
}

/// Reads every `*.toml` in `dir`; broken files are logged and skipped.
/// Colors a file leaves out come from Nord Dark or Nord Light, matching its `base`.
fn load_user_themes(dir: &Path, builtin: &[Arc<Theme>]) -> Vec<Arc<Theme>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            log::debug!("no user themes folder at {}", dir.display());
            return Vec::new();
        }
        Err(err) => {
            log::warn!("cannot read the themes folder {}: {err}", dir.display());
            return Vec::new();
        }
    };
    let fallback = |base| {
        let id = if base == Base::Light {
            "nord-light"
        } else {
            DEFAULT_THEME
        };
        let theme = builtin
            .iter()
            .find(|t| t.id == id)
            .expect("the fallback theme is built in");
        (theme.palette, theme.extras)
    };
    let mut out: Vec<Arc<Theme>> = Vec::new();
    for path in entries.flatten().map(|e| e.path()) {
        if path.extension().and_then(|e| e.to_str()) != Some("toml") {
            continue;
        }
        let Some(id) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        if builtin.iter().any(|t| t.id == id) {
            log::warn!(
                "ignoring theme {}: id clashes with a built-in theme",
                path.display()
            );
            continue;
        }
        match std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|text| parse_theme(id, &text, fallback))
        {
            Ok(theme) => out.push(Arc::new(theme)),
            Err(err) => log::warn!("ignoring theme {}: {err}", path.display()),
        }
    }
    out.sort_by_key(|t| t.name.to_lowercase());
    out
}

fn registry() -> &'static RwLock<Vec<Arc<Theme>>> {
    static THEMES: OnceLock<RwLock<Vec<Arc<Theme>>>> = OnceLock::new();
    THEMES.get_or_init(|| RwLock::new(scan()))
}

fn scan() -> Vec<Arc<Theme>> {
    let mut all = builtins();
    if let Some(dir) = Settings::themes_dir() {
        let user = load_user_themes(&dir, &all);
        all.extend(user);
    }
    all
}

/// All themes: built-ins first, then user themes by name.
pub fn themes() -> Vec<Arc<Theme>> {
    registry().read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Rescans the user themes folder.
pub fn reload() {
    let all = scan();
    *registry().write().unwrap_or_else(|e| e.into_inner()) = all;
}

/// The theme with `id`, or the default theme when there is none.
fn find(id: &str) -> Arc<Theme> {
    let all = themes();
    all.iter()
        .find(|t| t.id == id)
        .or_else(|| all.iter().find(|t| t.id == DEFAULT_THEME))
        .cloned()
        .expect("default theme exists")
}

struct Active {
    theme: Arc<Theme>,
    colors: Colors,
}

impl Active {
    fn new(theme: Arc<Theme>) -> Self {
        let colors = Colors::derive(&theme.design());
        Self { theme, colors }
    }
}

fn active() -> &'static RwLock<Active> {
    static ACTIVE: OnceLock<RwLock<Active>> = OnceLock::new();
    ACTIVE.get_or_init(|| RwLock::new(Active::new(find(DEFAULT_THEME))))
}

fn tokens() -> Colors {
    active().read().unwrap_or_else(|e| e.into_inner()).colors
}

fn extras() -> Extras {
    active()
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .theme
        .extras
}

pub fn is_light() -> bool {
    active()
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .theme
        .base
        == Base::Light
}

/// Accessors named after what the views paint, each returning a design system token.
macro_rules! accessors {
    ($source:ident: $($name:ident = $field:ident),*) => {$(
        pub fn $name() -> Color32 {
            $source().$field
        }
    )*};
}
accessors!(tokens:
    bg = bg,
    panel_hi = hi,
    border = border,
    text = text,
    dim = dim,
    accent = accent,
    accent_text = accent_text,
    on_accent = on_accent,
    error = error_text,
    selection_bg = selected_bg,
    selection_text = selected_text
);
accessors!(extras: header_text = header_text, selected = selected);

pub fn age_color(bucket: AgeBucket) -> Color32 {
    let p = extras();
    match bucket {
        AgeBucket::Minutes => p.age_minutes,
        AgeBucket::Hours => p.age_hours,
        AgeBucket::Days => p.age_days,
        AgeBucket::Weeks => p.age_weeks,
        AgeBucket::Months => p.age_months,
        AgeBucket::Years => p.age_years,
    }
}

/// Tab group colors, the same in every theme apart from a variant for light ones.
pub fn group_color(color: GroupColor) -> Color32 {
    let (dark, light) = match color {
        GroupColor::Blue => (0x7AB8FF, 0x0060DF),
        GroupColor::Purple => (0xC69BFF, 0x8A3FE0),
        GroupColor::Cyan => (0x5FD4E6, 0x00798A),
        GroupColor::Orange => (0xFFA95C, 0xB85200),
        GroupColor::Yellow => (0xF5D65C, 0xF5C400),
        GroupColor::Pink => (0xFF8FC4, 0xC4307A),
        GroupColor::Green => (0x7FD98F, 0x1A7F37),
        GroupColor::Gray => (0xB4BCC8, 0x5B6474),
        GroupColor::Red => (0xFF8A85, 0xC9252D),
    };
    rgb(if is_light() { light } else { dark })
}

/// Text on a fill of `group_color(color)`.
pub fn group_ink(color: GroupColor) -> Color32 {
    rgb(match (is_light(), color) {
        (false, _) => 0x1D2330,
        // Light yellow is too pale for white text.
        (true, GroupColor::Yellow) => 0x2E3440,
        (true, _) => 0xFFFFFF,
    })
}

fn rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

pub fn list_style() -> TextStyle {
    TextStyle::Name("List".into())
}

pub fn tree_style() -> TextStyle {
    TextStyle::Name("Tree".into())
}

/// Row height for a text size: at least `min`, and the font size plus padding.
pub fn row_height(min: f32, font_size: f32) -> f32 {
    min.max(font_size + 6.0)
}

/// The installed fonts; scanning them is slow, so it happens once per process.
fn system_fonts() -> &'static fontdb::Database {
    static DB: OnceLock<fontdb::Database> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = fontdb::Database::new();
        db.load_system_fonts();
        db
    })
}

/// Sorted, deduplicated installed font family names (scanned once).
pub fn system_font_families() -> &'static [String] {
    static FAMILIES: OnceLock<Vec<String>> = OnceLock::new();
    FAMILIES.get_or_init(|| {
        let db = system_fonts();
        let mut names: Vec<String> = db
            .faces()
            .flat_map(|f| f.families.iter().map(|(n, _)| n.clone()))
            .collect();
        names.sort_by_key(|n| n.to_lowercase());
        names.dedup();
        names
    })
}

/// Loads the first installed family of `families`.
fn load_font(families: &[&str]) -> Option<egui::FontData> {
    let db = system_fonts();
    families.iter().find_map(|family| {
        let query = fontdb::Query {
            families: &[fontdb::Family::Name(family)],
            ..Default::default()
        };
        let id = db.query(&query)?;
        db.with_face_data(id, |data, index| {
            let mut font = egui::FontData::from_owned(data.to_vec());
            font.index = index;
            font
        })
    })
}

/// System fonts with Simplified Chinese glyphs on Linux, Windows and macOS. Nothing is bundled to keep the binary small;
/// without one of these installed, Chinese text shows as boxes.
const CJK_FONTS: &[&str] = &[
    "Noto Sans CJK SC",
    "Noto Sans SC",
    "Source Han Sans SC",
    "WenQuanYi Micro Hei",
    "WenQuanYi Zen Hei",
    "Droid Sans Fallback",
    "Microsoft YaHei",
    "SimSun",
    "PingFang SC",
    "Hiragino Sans GB",
    "Heiti SC",
];

/// The system font with Simplified Chinese glyphs, if any. Looked up and copied once.
fn cjk_font() -> Option<&'static Arc<egui::FontData>> {
    static CJK: OnceLock<Option<Arc<egui::FontData>>> = OnceLock::new();
    CJK.get_or_init(|| {
        let font = load_font(CJK_FONTS);
        match &font {
            Some(_) => log::info!("found a system font with Chinese glyphs"),
            None => log::debug!("no system font with Chinese glyphs found"),
        }
        font.map(Arc::new)
    })
    .as_ref()
}

/// Whether a system font with Simplified Chinese glyphs is installed.
pub fn cjk_font_found() -> bool {
    cjk_font().is_some()
}

fn install_user_font(fonts: &mut egui::FontDefinitions, family: Option<&str>) {
    let Some(family) = family else { return };
    let Some(data) = load_font(&[family]) else {
        log::warn!("configured font family {family:?} is not installed");
        return;
    };
    fonts.font_data.insert("user".to_owned(), data.into());
    if let Some(list) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
        list.insert(0, "user".to_owned());
    }
}

fn install_cjk_font(fonts: &mut egui::FontDefinitions) {
    let Some(data) = cjk_font() else {
        log::warn!("Chinese is selected but no system font with Chinese glyphs is installed");
        return;
    };
    fonts.font_data.insert("cjk".to_owned(), data.clone());
    for list in fonts.families.values_mut() {
        list.push("cjk".to_owned());
    }
}

/// Installs `family` as the first proportional font and, for Chinese, a CJK fallback last.
/// Only touches egui when one of them changed.
fn apply_font(ctx: &egui::Context, family: Option<&str>, cjk: bool) {
    type Applied = (Option<String>, bool);
    static LAST: Mutex<Option<Applied>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let wanted = (family.map(str::to_owned), cjk);
    if last.as_ref() == Some(&wanted) {
        return;
    }
    let mut fonts = egui::FontDefinitions::default();
    install_user_font(&mut fonts, family);
    if cjk {
        install_cjk_font(&mut fonts);
    }
    ctx.set_fonts(fonts);
    *last = Some(wanted);
}

/// Display name of a theme: translated for built-in themes, the file's `name` otherwise.
pub fn display_name(theme: &Theme) -> String {
    let key = format!("theme.{}", theme.id);
    fx_app::i18n::find_in(fx_app::i18n::current(), &key)
        .map_or_else(|| theme.name.clone(), str::to_owned)
}

/// Extra vertical room between the rows of file lists; the design system's gap would inflate them.
const ROW_GAP: f32 = 3.0;

/// Keeps the rows of a file list as dense as the density setting asks.
pub fn dense_rows(ui: &mut egui::Ui) {
    ui.spacing_mut().item_spacing.y = ROW_GAP;
}

/// Applies the chosen theme with the design system's metrics, then fx's list and tree text styles.
pub fn apply(ctx: &egui::Context, settings: &Settings) {
    apply_font(
        ctx,
        settings.font_family.as_deref(),
        settings.language.needs_cjk(),
    );
    let chosen = find(&settings.theme);
    design::apply(ctx, &chosen.design());
    let lists = [
        (list_style(), settings.list_font_size),
        (tree_style(), settings.tree_font_size),
    ];
    ctx.all_styles_mut(|style| {
        for (text_style, size) in &lists {
            style
                .text_styles
                .insert(text_style.clone(), FontId::proportional(*size));
        }
    });
    *active().write().unwrap_or_else(|e| e.into_inner()) = Active::new(chosen);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_height_grows_with_font() {
        assert_eq!(row_height(20.0, 13.0), 20.0);
        assert_eq!(row_height(20.0, 32.0), 38.0);
        assert_eq!(row_height(28.0, 22.0), 28.0);
    }

    #[test]
    fn builtin_ids_are_unique_and_include_default() {
        let mut ids: Vec<_> = BUILTIN.iter().map(|(id, _)| *id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), BUILTIN.len());
        assert!(ids.contains(&DEFAULT_THEME));
    }

    #[test]
    fn user_theme_falls_back_to_base_and_broken_files_are_skipped() {
        let dir = std::env::temp_dir().join(format!("fx-themes-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, text: &str| std::fs::write(dir.join(name), text).unwrap();
        write(
            "mine.toml",
            "name = \"Mine\"\nbase = \"light\"\naccent = \"#ff0000\"\n",
        );
        write(
            "bad.toml",
            "name = \"Bad\"\nbase = \"light\"\nbg = \"nope\"\n",
        );
        write("junk.toml", "not toml [");
        write("nord-dark.toml", "name = \"Clash\"\nbase = \"dark\"\n");
        let all = builtins();
        let user = load_user_themes(&dir, &all);
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(user.len(), 1);
        let nord_light = all.iter().find(|t| t.id == "nord-light").unwrap();
        assert_eq!(user[0].palette.accent, Color32::from_rgb(255, 0, 0));
        assert_eq!(user[0].palette.bg, nord_light.palette.bg);
    }

    #[test]
    fn builtin_themes_layer_fx_colors_on_a_design_palette() {
        for theme in builtins() {
            let design_id = theme.id.strip_prefix(OWN_PREFIX).unwrap_or(&theme.id);
            // `design::find` falls back to its default for an id it does not know.
            assert_eq!(design::find(design_id).id, design_id);
            let e = theme.extras;
            let colors = [
                e.header_text,
                e.selected,
                e.age_minutes,
                e.age_hours,
                e.age_days,
                e.age_weeks,
                e.age_months,
                e.age_years,
            ];
            assert!(!colors.contains(&Color32::BLACK), "{}: {e:?}", theme.id);
        }
    }

    #[test]
    fn a_theme_file_sets_palette_and_fx_colors_over_its_base() {
        let base = builtin("nord-dark", include_str!("../themes/nord-dark.toml"));
        let fallback = |_| (base.palette, base.extras);
        let text =
            "name = \"M\"\nbase = \"dark\"\nselection_bg = \"#00ff00\"\nage_days = \"#0000ff\"\n";
        let theme = parse_theme("m", text, fallback).unwrap();
        assert_eq!(theme.palette.selection_bg, Color32::GREEN);
        assert_eq!(theme.extras.selected, Color32::GREEN);
        assert_eq!(theme.extras.age_days, Color32::BLUE);
        assert_eq!(theme.extras.age_weeks, base.extras.age_weeks);
        assert_eq!(theme.palette.accent, base.palette.accent);
    }

    #[test]
    fn group_chips_are_readable_in_both_variants() {
        for color in GroupColor::ALL {
            let ratio = design::contrast(group_color(color), group_ink(color));
            assert!(ratio >= 3.0, "{color:?}: {ratio}");
        }
    }

    #[test]
    fn unknown_theme_id_falls_back_to_default() {
        assert_eq!(find("does-not-exist").id, DEFAULT_THEME);
    }
}
