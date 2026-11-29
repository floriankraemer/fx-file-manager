//! Rasterising a resolved icon id into pixels a view can blit.

use std::path::Path;

use resvg::tiny_skia;
use resvg::usvg;

use crate::{Appearance, IconError, IconPack};

/// Where a pack's files come from.
///
/// A trait rather than a path, because a built-in plugin's SVGs are
/// embedded in the binary and an installed plugin's are on disk, and the
/// renderer must work the same for both. The implementation lives with the
/// caller — this crate deliberately does not depend on `plugin-host`
/// (IDE ADR-0026).
///
/// `relative` is what [`IconPack::asset_path`] returned: relative to the
/// pack description, never absolute.
pub trait IconAssets {
    /// Read one asset, or say why not.
    fn read(&self, relative: &Path) -> Result<Vec<u8>, IconError>;
}

/// One rasterised icon.
///
/// `pixels` is **premultiplied RGBA8**, `width * height * 4` bytes, row
/// major. The format is not arbitrary: the FFI seam wraps these bytes in
/// `QImage::Format_RGBA8888_Premultiplied`, which matches tiny-skia's byte
/// order exactly. Qt's `Format_ARGB32_Premultiplied` is BGRA on
/// little-endian and would need a per-pixel swizzle, so "simplifying" this
/// to ARGB32 turns every icon's red and blue channels around.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedIcon {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Rasterise `icon_id` from `pack` at `px` by `px`.
///
/// Nothing is cached here: the caller keeps the result in whatever form it draws, and a second
/// copy of the pixels would never be read.
///
/// An icon id with no asset behind it — a pack table naming art that
/// was never shipped — falls back to the pack's default file icon
/// rather than failing the row: a tree with one wrong icon is better
/// than a tree with an error dialog. Only a default that is *itself*
/// missing is an error.
pub fn render(
    pack: &IconPack,
    assets: &dyn IconAssets,
    icon_id: &str,
    px: u32,
) -> Result<RenderedIcon, IconError> {
    let fallback = pack.default_file_icon(Appearance::Dark);
    match rasterise(pack, assets, icon_id, px) {
        Err(err) if icon_id != fallback => {
            log::debug!("icon {icon_id} unavailable, using {fallback}: {err}");
            rasterise(pack, assets, fallback, px)
        }
        result => result,
    }
}

/// Safety ceiling on a rasterised SVG's longer side, so an SVG with an
/// absurd `viewBox` never produces a multi-hundred-megabyte pixmap.
const MAX_SVG_DIMENSION: u32 = 4096;

/// Rasterises arbitrary SVG bytes at their own intrinsic size (scaled down
/// to fit `MAX_SVG_DIMENSION` when larger), for viewers that show an SVG
/// as an image rather than a themed icon.
///
/// Reuses this crate's own `resvg`/`usvg` pipeline rather than a second SVG
/// rasteriser: the byte order and premultiplication of [`RenderedIcon`] are
/// exactly [`render`]'s, so a consumer decodes both the same
/// way.
pub fn rasterise_svg(svg_bytes: &[u8]) -> Result<RenderedIcon, IconError> {
    let tree = usvg::Tree::from_data(svg_bytes, &usvg::Options::default()).map_err(|e| {
        IconError::MalformedSvg {
            icon: "<image>".to_owned(),
            message: e.to_string(),
        }
    })?;

    let size = tree.size();
    let longest = size.width().max(size.height()).max(1.0);
    let scale = (MAX_SVG_DIMENSION as f32 / longest).min(1.0);
    let width = (size.width() * scale).round().max(1.0) as u32;
    let height = (size.height() * scale).round().max(1.0) as u32;

    let mut pixmap = tiny_skia::Pixmap::new(width, height)
        .ok_or(IconError::UnsupportedSize(width.max(height)))?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );

    Ok(RenderedIcon {
        width,
        height,
        pixels: pixmap.take(),
    })
}

fn rasterise(
    pack: &IconPack,
    assets: &dyn IconAssets,
    icon_id: &str,
    px: u32,
) -> Result<RenderedIcon, IconError> {
    let svg = assets.read(&pack.asset_path(icon_id))?;
    let tree = usvg::Tree::from_data(&svg, &usvg::Options::default()).map_err(|e| {
        IconError::MalformedSvg {
            icon: icon_id.to_owned(),
            message: e.to_string(),
        }
    })?;

    let mut pixmap = tiny_skia::Pixmap::new(px, px).ok_or(IconError::UnsupportedSize(px))?;
    let size = tree.size();
    // Fit and centre rather than stretch: an icon authored on a non-square
    // canvas should keep its proportions, and every row in the tree is the
    // same square regardless.
    let scale = (px as f32 / size.width()).min(px as f32 / size.height());
    let dx = (px as f32 - size.width() * scale) / 2.0;
    let dy = (px as f32 - size.height() * scale) / 2.0;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_translate(dx, dy).pre_scale(scale, scale),
        &mut pixmap.as_mut(),
    );

    Ok(RenderedIcon {
        width: px,
        height: px,
        pixels: pixmap.take(),
    })
}

/// Curve flattening resolution: segments per Bezier in [`svg_polylines`].
const CURVE_STEPS: usize = 12;

/// The outlines of an SVG's paths as polylines in its own coordinates, for a view that strokes
/// them itself so the lines render as sharp as any other line it draws.
pub fn svg_polylines(svg_bytes: &[u8]) -> Result<Vec<Vec<[f32; 2]>>, IconError> {
    let tree = usvg::Tree::from_data(svg_bytes, &usvg::Options::default()).map_err(|e| {
        IconError::MalformedSvg {
            icon: "<image>".to_owned(),
            message: e.to_string(),
        }
    })?;
    let mut lines = Vec::new();
    collect_polylines(tree.root(), &mut lines);
    Ok(lines)
}

fn collect_polylines(group: &usvg::Group, lines: &mut Vec<Vec<[f32; 2]>>) {
    for node in group.children() {
        match node {
            usvg::Node::Group(inner) => collect_polylines(inner, lines),
            usvg::Node::Path(path) => lines.extend(flatten(path.data())),
            _ => {}
        }
    }
}

fn flatten(path: &tiny_skia::Path) -> Vec<Vec<[f32; 2]>> {
    use tiny_skia::PathSegment::{Close, CubicTo, LineTo, MoveTo, QuadTo};
    let mut lines: Vec<Vec<[f32; 2]>> = Vec::new();
    let mut at = [0.0, 0.0];
    for seg in path.segments() {
        match seg {
            MoveTo(p) => {
                at = [p.x, p.y];
                lines.push(vec![at]);
            }
            LineTo(p) => push_point(&mut lines, &mut at, [p.x, p.y]),
            QuadTo(c, p) => {
                let (from, c, p) = (at, [c.x, c.y], [p.x, p.y]);
                curve(&mut lines, &mut at, |t| quad(from, c, p, t));
            }
            CubicTo(c1, c2, p) => {
                let (from, c1, c2, p) = (at, [c1.x, c1.y], [c2.x, c2.y], [p.x, p.y]);
                curve(&mut lines, &mut at, |t| cubic(from, c1, c2, p, t));
            }
            Close => {
                if let Some(first) = lines.last().and_then(|l| l.first().copied()) {
                    push_point(&mut lines, &mut at, first);
                }
            }
        }
    }
    lines
}

fn curve(lines: &mut [Vec<[f32; 2]>], at: &mut [f32; 2], point: impl Fn(f32) -> [f32; 2]) {
    for i in 1..=CURVE_STEPS {
        push_point(lines, at, point(i as f32 / CURVE_STEPS as f32));
    }
}

fn quad(a: [f32; 2], c: [f32; 2], p: [f32; 2], t: f32) -> [f32; 2] {
    let u = 1.0 - t;
    std::array::from_fn(|k| u * u * a[k] + 2.0 * u * t * c[k] + t * t * p[k])
}

fn cubic(a: [f32; 2], c1: [f32; 2], c2: [f32; 2], p: [f32; 2], t: f32) -> [f32; 2] {
    let u = 1.0 - t;
    std::array::from_fn(|k| {
        u * u * u * a[k] + 3.0 * u * u * t * c1[k] + 3.0 * u * t * t * c2[k] + t * t * t * p[k]
    })
}

fn push_point(lines: &mut [Vec<[f32; 2]>], at: &mut [f32; 2], p: [f32; 2]) {
    *at = p;
    if let Some(line) = lines.last_mut() {
        line.push(p);
    }
}

#[cfg(test)]
mod rasterise_svg_tests {
    use super::*;

    fn svg_with_viewbox(width: u32, height: u32) -> Vec<u8> {
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}"><rect width="{width}" height="{height}" fill="#dea584"/></svg>"##
        )
        .into_bytes()
    }

    #[test]
    fn a_small_svg_rasterises_at_its_own_intrinsic_size() {
        let icon = rasterise_svg(&svg_with_viewbox(32, 16)).expect("renders");
        assert_eq!((icon.width, icon.height), (32, 16));
        assert_eq!(icon.pixels.len(), 32 * 16 * 4);
        assert!(
            icon.pixels.as_chunks::<4>().0.iter().any(|px| px[3] != 0),
            "a filled rect must produce opaque pixels"
        );
    }

    #[test]
    fn an_oversized_svg_is_scaled_down_to_the_ceiling_preserving_aspect() {
        let icon = rasterise_svg(&svg_with_viewbox(20_000, 10_000)).expect("renders");
        assert_eq!(icon.width, MAX_SVG_DIMENSION);
        assert_eq!(icon.height, MAX_SVG_DIMENSION / 2);
    }

    #[test]
    fn malformed_svg_bytes_are_a_typed_error_rather_than_a_panic() {
        assert!(matches!(
            rasterise_svg(b"not an svg"),
            Err(IconError::MalformedSvg { .. })
        ));
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::PathBuf;

    use super::*;

    const PACK: &str = r#"
id = "fixture"
label = "Fixture"
default_file = "file"
default_folder = "folder"
default_folder_open = "folder-open"
default_root_folder = "folder-root"

[file_extensions]
rs = "rust"
xyz = "never-shipped"
"#;

    /// A filled square, so every pixel of the output carries alpha.
    fn svg(colour: &str) -> Vec<u8> {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"><rect width="16" height="16" fill="{colour}"/></svg>"#
        )
        .into_bytes()
    }

    #[derive(Default)]
    struct MapAssets {
        files: HashMap<PathBuf, Vec<u8>>,
    }

    impl IconAssets for MapAssets {
        fn read(&self, relative: &Path) -> Result<Vec<u8>, IconError> {
            self.files
                .get(relative)
                .cloned()
                .ok_or_else(|| IconError::UnreadableAsset {
                    path: relative.display().to_string(),
                    message: "no such asset".into(),
                })
        }
    }

    fn fixture() -> (IconPack, MapAssets) {
        let pack = IconPack::from_toml_str(PACK).expect("fixture pack parses");
        let mut assets = MapAssets::default();
        assets.files.insert(pack.asset_path("rust"), svg("#dea584"));
        assets.files.insert(pack.asset_path("file"), svg("#6d8086"));
        assets
            .files
            .insert(pack.asset_path("broken"), b"<svg".to_vec());
        (pack, assets)
    }

    #[test]
    fn a_rendered_icon_has_the_requested_size_and_a_non_empty_alpha_channel() {
        let (pack, assets) = fixture();
        let icon = render(&pack, &assets, "rust", 24).expect("renders");

        assert_eq!((icon.width, icon.height), (24, 24));
        assert_eq!(icon.pixels.len(), 24 * 24 * 4);
        assert!(
            icon.pixels.as_chunks::<4>().0.iter().any(|px| px[3] != 0),
            "a filled square must produce opaque pixels"
        );
    }

    #[test]
    fn an_icon_id_with_no_asset_falls_back_to_the_pack_default() {
        let (pack, assets) = fixture();

        let fallback = render(&pack, &assets, "never-shipped", 16)
            .expect("falls back rather than failing the row");
        let default = render(&pack, &assets, "file", 16).expect("renders");

        assert_eq!(fallback.pixels, default.pixels);
    }

    #[test]
    fn a_missing_default_icon_is_an_error_rather_than_an_endless_fallback() {
        let pack = IconPack::from_toml_str(PACK).expect("parses");
        let assets = MapAssets::default();
        assert!(matches!(
            render(&pack, &assets, "file", 16),
            Err(IconError::UnreadableAsset { .. })
        ));
    }

    #[test]
    fn malformed_svg_is_a_typed_error_rather_than_a_panic() {
        let (_, assets) = fixture();
        // Asked for directly, with the default present, `broken` falls back
        // — so ask for it *as* the default to see the error itself.
        let pack_with_broken_default = IconPack::from_toml_str(
            &PACK.replace(r#"default_file = "file""#, r#"default_file = "broken""#),
        )
        .expect("parses");
        assert!(matches!(
            render(&pack_with_broken_default, &assets, "broken", 16),
            Err(IconError::MalformedSvg { .. })
        ));
    }

    #[test]
    fn a_size_no_pixmap_can_hold_is_a_typed_error() {
        let (pack, assets) = fixture();
        assert!(matches!(
            render(&pack, &assets, "rust", 0),
            Err(IconError::UnsupportedSize(0))
        ));
    }
}

#[cfg(test)]
mod svg_polylines_tests {
    use super::*;

    #[test]
    fn an_arc_and_a_polyline_flatten_to_points() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="m15 10 5 5-5 5"/><path d="M4 4v7a4 4 0 0 0 4 4h12"/></svg>"#;
        let lines = svg_polylines(svg).expect("parses");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0], vec![[15.0, 10.0], [20.0, 15.0], [15.0, 20.0]]);
        let corner = &lines[1];
        assert_eq!(corner.first(), Some(&[4.0, 4.0]));
        assert_eq!(corner.last(), Some(&[20.0, 15.0]));
        assert!(corner.len() > 4, "the arc is subdivided");
    }
}
