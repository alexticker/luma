//! Decoupled, zero-dependency, cached standalone `.svg` icon system matching WinUI 3's
//! `IconSource` / `PathIcon` design.
//!
//! Apps supply their own `.svg` assets (typically embedded via `include_str!`) or raw SVG path
//! data through [`IconSource`]. Each `&'static str` source is parsed and compiled into Direct2D
//! [`Path`]s **once** per process lifetime and cached in a lock-protected static map keyed by
//! `(ptr, len)`.

use crate::tokens::FluentColors;
use nsh_core::{
    canvas::{FillRule, LineCap, Path, svg_path},
    color::Hsla,
    element::{AdaptiveColor, Painter, canvas, color as resolve_color},
    geometry::{Bounds, Point, Size, px},
    prelude::*,
};
use std::{
    collections::HashMap,
    f32::consts::TAU,
    sync::{Arc, OnceLock, RwLock},
};

const DEFAULT_VIEWBOX: f32 = 20.0;

/// WinUI 3-style icon source passed to [`paint_icon`], [`icon`], [`icon_colored`], [`icon_sized`],
/// `SettingsCard`, `SettingsExpander`, and `NavigationView` items.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum IconSource {
    /// Full standalone `.svg` document text (e.g. `include_str!("../../assets/icons/settings.svg")`).
    Svg(&'static str),
    /// Raw SVG path `d` string with explicit `viewBox` dimensions (`width × height`).
    Path {
        data: &'static str,
        viewbox_w: f32,
        viewbox_h: f32,
    },
}

impl IconSource {
    /// Creates an [`IconSource::Svg`] from standalone `.svg` markup.
    #[inline]
    pub const fn svg(svg: &'static str) -> Self {
        Self::Svg(svg)
    }

    /// Creates an [`IconSource::Path`] from raw SVG path `d` data on the default `20×20` viewBox.
    #[inline]
    pub const fn path(data: &'static str) -> Self {
        Self::Path {
            data,
            viewbox_w: DEFAULT_VIEWBOX,
            viewbox_h: DEFAULT_VIEWBOX,
        }
    }

    /// Creates an [`IconSource::Path`] from raw SVG path `d` data with explicit viewBox dimensions.
    #[inline]
    pub const fn path_with_viewbox(data: &'static str, width: f32, height: f32) -> Self {
        Self::Path {
            data,
            viewbox_w: width,
            viewbox_h: height,
        }
    }

    /// Intrinsic `(width, height)` of the icon's `viewBox` (falls back to `(20.0, 20.0)` if
    /// missing or invalid).
    pub fn viewbox_size(self) -> (f32, f32) {
        match self {
            Self::Svg(svg) => {
                let parsed = cached_svg(svg);
                (parsed.viewbox_w, parsed.viewbox_h)
            }
            Self::Path {
                viewbox_w,
                viewbox_h,
                ..
            } => sanitize_viewbox(viewbox_w, viewbox_h),
        }
    }

    /// Rendered DIP width for a given DIP `size` (height), scaling proportionally by
    /// `viewbox_w / viewbox_h` (e.g. a `30×20` HDR SVG at `size = 18.0` yields `27.0`).
    #[inline]
    pub fn width_for_size(self, size: f32) -> f32 {
        let (vw, vh) = self.viewbox_size();
        size * (vw / vh)
    }
}

impl From<&'static str> for IconSource {
    #[inline]
    fn from(svg: &'static str) -> Self {
        Self::Svg(svg)
    }
}

#[inline]
fn sanitize_viewbox(w: f32, h: f32) -> (f32, f32) {
    if w.is_finite() && w > 0.0 && h.is_finite() && h > 0.0 {
        (w, h)
    } else {
        (DEFAULT_VIEWBOX, DEFAULT_VIEWBOX)
    }
}

// ── Process-wide Static Caches ───────────────────────────────────────────────

#[derive(Debug)]
struct ParsedSvg {
    min_x: f32,
    min_y: f32,
    viewbox_w: f32,
    viewbox_h: f32,
    shapes: Vec<SvgShape>,
}

#[derive(Debug)]
enum SvgShape {
    Path {
        path: Path,
        fill: bool,
        fill_rule: FillRule,
        stroke: bool,
        stroke_width: f32,
        line_cap: LineCap,
    },
    Circle {
        cx: f32,
        cy: f32,
        r: f32,
        fill: bool,
        stroke: bool,
        stroke_width: f32,
        line_cap: LineCap,
    },
    Line {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        stroke: bool,
        stroke_width: f32,
        line_cap: LineCap,
    },
    Rect {
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        radius: f32,
        fill: bool,
        stroke: bool,
        stroke_width: f32,
        line_cap: LineCap,
    },
}

type CacheKey = (usize, usize);
type StaticCache<T> = RwLock<HashMap<CacheKey, Arc<T>>>;

fn svg_cache() -> &'static StaticCache<ParsedSvg> {
    static CACHE: OnceLock<StaticCache<ParsedSvg>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

fn cached_svg(svg: &'static str) -> Arc<ParsedSvg> {
    let key: CacheKey = (svg.as_ptr() as usize, svg.len());
    let cache = svg_cache();
    if let Some(hit) = cache
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .get(&key)
        .cloned()
    {
        return hit;
    }
    let parsed = Arc::new(parse_svg(svg));
    let mut guard = cache.write().unwrap_or_else(|e| e.into_inner());
    Arc::clone(guard.entry(key).or_insert(parsed))
}

fn raw_path_cache() -> &'static StaticCache<Path> {
    static CACHE: OnceLock<StaticCache<Path>> = OnceLock::new();
    CACHE.get_or_init(|| RwLock::new(HashMap::new()))
}

fn cached_raw_path(data: &'static str) -> Arc<Path> {
    let key: CacheKey = (data.as_ptr() as usize, data.len());
    let cache = raw_path_cache();
    if let Some(hit) = cache
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .get(&key)
        .cloned()
    {
        return hit;
    }
    let compiled = Arc::new(svg_path(data));
    let mut guard = cache.write().unwrap_or_else(|e| e.into_inner());
    Arc::clone(guard.entry(key).or_insert(compiled))
}

// ── Lightweight Zero-Dependency SVG Parser ───────────────────────────────────

#[derive(Clone, Copy, Debug)]
struct SvgStyle {
    fill: bool,
    fill_rule: FillRule,
    stroke: bool,
    stroke_width: f32,
    line_cap: LineCap,
}

impl Default for SvgStyle {
    fn default() -> Self {
        Self {
            fill: true,
            fill_rule: FillRule::NonZero,
            stroke: false,
            stroke_width: 1.0,
            line_cap: LineCap::Butt,
        }
    }
}

impl SvgStyle {
    fn apply_attrs(mut self, attrs: &[(&str, &str)]) -> Self {
        let mut inline_style = None;
        for &(name, value) in attrs {
            if name.eq_ignore_ascii_case("style") {
                inline_style = Some(value);
            } else {
                self.apply_property(name, value);
            }
        }
        if let Some(css) = inline_style {
            for decl in css.split(';') {
                if let Some((k, v)) = decl.split_once(':') {
                    self.apply_property(k.trim(), v.trim());
                }
            }
        }
        self
    }

    fn apply_property(&mut self, name: &str, value: &str) {
        if name.eq_ignore_ascii_case("fill") {
            if let Some(enabled) = parse_paint(value) {
                self.fill = enabled;
            }
        } else if name.eq_ignore_ascii_case("fill-rule") {
            if let Some(rule) = parse_fill_rule(value) {
                self.fill_rule = rule;
            }
        } else if name.eq_ignore_ascii_case("fill-opacity") {
            if let Some(op) = parse_svg_number(value)
                && op <= 0.0
            {
                self.fill = false;
            }
        } else if name.eq_ignore_ascii_case("stroke") {
            if let Some(enabled) = parse_paint(value) {
                self.stroke = enabled;
            }
        } else if name.eq_ignore_ascii_case("stroke-width") {
            if let Some(w) = parse_svg_number(value)
                && w >= 0.0
            {
                self.stroke_width = w;
            }
        } else if name.eq_ignore_ascii_case("stroke-opacity") {
            if let Some(op) = parse_svg_number(value)
                && op <= 0.0
            {
                self.stroke = false;
            }
        } else if name.eq_ignore_ascii_case("stroke-linecap")
            && let Some(cap) = parse_line_cap(value)
        {
            self.line_cap = cap;
        }
    }
}

fn parse_paint(value: &str) -> Option<bool> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("inherit") {
        None
    } else if trimmed.eq_ignore_ascii_case("none") || trimmed.eq_ignore_ascii_case("transparent") {
        Some(false)
    } else {
        Some(true)
    }
}

fn parse_fill_rule(value: &str) -> Option<FillRule> {
    let trimmed = value.trim();
    if trimmed.eq_ignore_ascii_case("evenodd") {
        Some(FillRule::EvenOdd)
    } else if trimmed.eq_ignore_ascii_case("nonzero") {
        Some(FillRule::NonZero)
    } else {
        None
    }
}

fn parse_line_cap(value: &str) -> Option<LineCap> {
    let trimmed = value.trim();
    if trimmed.eq_ignore_ascii_case("round") {
        Some(LineCap::Round)
    } else if trimmed.eq_ignore_ascii_case("square") {
        Some(LineCap::Square)
    } else if trimmed.eq_ignore_ascii_case("butt") {
        Some(LineCap::Butt)
    } else {
        None
    }
}

fn parse_svg_number(value: &str) -> Option<f32> {
    let trimmed = value.trim();
    if trimmed.is_empty() || trimmed.ends_with('%') {
        return None;
    }
    let bytes = trimmed.as_bytes();
    let num_str = if bytes.len() >= 2 && bytes[bytes.len() - 2..].eq_ignore_ascii_case(b"px") {
        trimmed[..trimmed.len() - 2].trim_end()
    } else {
        trimmed
    };
    let v = num_str.parse::<f32>().ok()?;
    v.is_finite().then_some(v)
}

fn parse_viewbox(value: &str) -> Option<(f32, f32, f32, f32)> {
    let mut parts = value
        .split(|c: char| c.is_ascii_whitespace() || c == ',')
        .filter(|s| !s.is_empty());
    let min_x = parse_svg_number(parts.next()?)?;
    let min_y = parse_svg_number(parts.next()?)?;
    let w = parse_svg_number(parts.next()?)?;
    let h = parse_svg_number(parts.next()?)?;
    if w > 0.0 && h > 0.0 {
        Some((min_x, min_y, w, h))
    } else {
        None
    }
}

fn attr_value<'a>(attrs: &[(&'a str, &'a str)], key: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|&&(k, _)| k.eq_ignore_ascii_case(key))
        .map(|&(_, v)| v)
}

fn strip_namespace(tag: &str) -> &str {
    match tag.rsplit_once(':') {
        Some((_, local)) => local,
        None => tag,
    }
}

fn is_ignored_container(local_name: &str) -> bool {
    local_name.eq_ignore_ascii_case("defs")
        || local_name.eq_ignore_ascii_case("clippath")
        || local_name.eq_ignore_ascii_case("mask")
        || local_name.eq_ignore_ascii_case("title")
        || local_name.eq_ignore_ascii_case("desc")
        || local_name.eq_ignore_ascii_case("metadata")
        || local_name.eq_ignore_ascii_case("style")
        || local_name.eq_ignore_ascii_case("lineargradient")
        || local_name.eq_ignore_ascii_case("radialgradient")
}

fn find_bytes(haystack: &[u8], start: usize, needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || start + needle.len() > haystack.len() {
        return None;
    }
    haystack[start..]
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|idx| start + idx)
}

fn skip_ws(bytes: &[u8], mut pos: usize) -> usize {
    while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
        pos += 1;
    }
    pos
}

fn is_name_char(b: u8) -> bool {
    !b.is_ascii_whitespace() && !matches!(b, b'/' | b'>' | b'=' | b'<' | b'"' | b'\'')
}

fn parse_svg(input: &str) -> ParsedSvg {
    let s = input.strip_prefix('\u{FEFF}').unwrap_or(input);
    let bytes = s.as_bytes();
    let len = bytes.len();

    let mut min_x = 0.0_f32;
    let mut min_y = 0.0_f32;
    let mut viewbox_w = DEFAULT_VIEWBOX;
    let mut viewbox_h = DEFAULT_VIEWBOX;
    let mut saw_svg = false;

    let mut style_stack: Vec<(&str, SvgStyle)> = vec![("", SvgStyle::default())];
    let mut ignored_stack: Vec<&str> = Vec::new();
    let mut shapes = Vec::new();
    let mut attrs: Vec<(&str, &str)> = Vec::new();

    let mut pos = 0;
    while pos < len {
        let Some(rel_lt) = bytes[pos..].iter().position(|&b| b == b'<') else {
            break;
        };
        pos += rel_lt + 1;
        if pos >= len {
            break;
        }

        // XML comment: `<!-- ... -->`
        if bytes[pos..].starts_with(b"!--") {
            match find_bytes(bytes, pos + 3, b"-->") {
                Some(end) => pos = end + 3,
                None => break,
            }
            continue;
        }

        // Processing instruction: `<?xml ... ?>`
        if bytes[pos] == b'?' {
            match find_bytes(bytes, pos + 1, b"?>") {
                Some(end) => pos = end + 2,
                None => break,
            }
            continue;
        }

        // CDATA section: `<![CDATA[ ... ]]>`
        if bytes[pos..].starts_with(b"![CDATA[") {
            match find_bytes(bytes, pos + 8, b"]]>") {
                Some(end) => pos = end + 3,
                None => break,
            }
            continue;
        }

        // DOCTYPE or other declaration: `<!...>`
        if bytes[pos] == b'!' {
            match bytes[pos + 1..].iter().position(|&b| b == b'>') {
                Some(end) => pos = pos + 1 + end + 1,
                None => break,
            }
            continue;
        }

        // Closing tag: `</name>`
        if bytes[pos] == b'/' {
            pos = skip_ws(bytes, pos + 1);
            let name_start = pos;
            while pos < len && is_name_char(bytes[pos]) {
                pos += 1;
            }
            let local = strip_namespace(&s[name_start..pos]);
            match bytes[pos..].iter().position(|&b| b == b'>') {
                Some(end) => pos += end + 1,
                None => pos = len,
            }

            if !ignored_stack.is_empty() {
                if ignored_stack
                    .last()
                    .is_some_and(|top| top.eq_ignore_ascii_case(local))
                {
                    ignored_stack.pop();
                }
            } else if style_stack.len() > 1
                && style_stack
                    .last()
                    .is_some_and(|&(name, _)| name.eq_ignore_ascii_case(local))
            {
                style_stack.pop();
            }
            continue;
        }

        // Opening or self-closing tag: `<tag attr="val" ...>`
        pos = skip_ws(bytes, pos);
        let name_start = pos;
        while pos < len && is_name_char(bytes[pos]) {
            pos += 1;
        }
        if pos == name_start {
            // Malformed `<` not followed by a valid tag name; skip past it safely.
            continue;
        }
        let local = strip_namespace(&s[name_start..pos]);

        attrs.clear();
        let mut self_closing = false;
        while pos < len {
            pos = skip_ws(bytes, pos);
            if pos >= len {
                break;
            }
            if bytes[pos] == b'>' {
                pos += 1;
                break;
            }
            if bytes[pos] == b'/' {
                self_closing = true;
                pos += 1;
                if pos < len && bytes[pos] == b'>' {
                    pos += 1;
                }
                break;
            }
            if bytes[pos] == b'<' {
                // Unclosed tag before next `<`; rewind so outer loop parses the next tag.
                break;
            }

            let attr_start = pos;
            while pos < len && is_name_char(bytes[pos]) {
                pos += 1;
            }
            if pos == attr_start {
                // Unexpected stray byte inside tag; advance by one byte to guarantee progress.
                pos += 1;
                continue;
            }
            let attr_name = &s[attr_start..pos];
            pos = skip_ws(bytes, pos);

            let attr_val = if pos < len && bytes[pos] == b'=' {
                pos = skip_ws(bytes, pos + 1);
                if pos < len && (bytes[pos] == b'"' || bytes[pos] == b'\'') {
                    let quote = bytes[pos];
                    pos += 1;
                    let val_start = pos;
                    while pos < len && bytes[pos] != quote {
                        pos += 1;
                    }
                    let val = &s[val_start..pos];
                    if pos < len && bytes[pos] == quote {
                        pos += 1;
                    }
                    val
                } else {
                    let val_start = pos;
                    while pos < len
                        && !bytes[pos].is_ascii_whitespace()
                        && !matches!(bytes[pos], b'/' | b'>' | b'<')
                    {
                        pos += 1;
                    }
                    &s[val_start..pos]
                }
            } else {
                ""
            };
            attrs.push((attr_name, attr_val));
        }

        if !ignored_stack.is_empty() {
            if !self_closing && is_ignored_container(local) {
                ignored_stack.push(local);
            }
            continue;
        }

        if is_ignored_container(local) {
            if !self_closing {
                ignored_stack.push(local);
            }
            continue;
        }

        let inherited = style_stack.last().map(|&(_, st)| st).unwrap_or_default();

        if local.eq_ignore_ascii_case("svg") {
            if !saw_svg {
                saw_svg = true;
                if let Some(vb) = attr_value(&attrs, "viewBox").and_then(parse_viewbox) {
                    (min_x, min_y, viewbox_w, viewbox_h) = vb;
                } else if let (Some(w), Some(h)) = (
                    attr_value(&attrs, "width").and_then(parse_svg_number),
                    attr_value(&attrs, "height").and_then(parse_svg_number),
                ) && w > 0.0
                    && h > 0.0
                {
                    (min_x, min_y, viewbox_w, viewbox_h) = (0.0, 0.0, w, h);
                }
            }
            if !self_closing {
                style_stack.push((local, inherited.apply_attrs(&attrs)));
            }
        } else if local.eq_ignore_ascii_case("g") {
            if !self_closing {
                style_stack.push((local, inherited.apply_attrs(&attrs)));
            }
        } else if local.eq_ignore_ascii_case("path") {
            if let Some(d) = attr_value(&attrs, "d").map(str::trim)
                && !d.is_empty()
            {
                let style = inherited.apply_attrs(&attrs);
                shapes.push(SvgShape::Path {
                    path: svg_path(d),
                    fill: style.fill,
                    fill_rule: style.fill_rule,
                    stroke: style.stroke,
                    stroke_width: style.stroke_width,
                    line_cap: style.line_cap,
                });
            }
        } else if local.eq_ignore_ascii_case("circle") {
            if let Some(r) = attr_value(&attrs, "r").and_then(parse_svg_number)
                && r > 0.0
            {
                let cx = attr_value(&attrs, "cx")
                    .and_then(parse_svg_number)
                    .unwrap_or(0.0);
                let cy = attr_value(&attrs, "cy")
                    .and_then(parse_svg_number)
                    .unwrap_or(0.0);
                let style = inherited.apply_attrs(&attrs);
                shapes.push(SvgShape::Circle {
                    cx,
                    cy,
                    r,
                    fill: style.fill,
                    stroke: style.stroke,
                    stroke_width: style.stroke_width,
                    line_cap: style.line_cap,
                });
            }
        } else if local.eq_ignore_ascii_case("line") {
            let x1 = attr_value(&attrs, "x1")
                .and_then(parse_svg_number)
                .unwrap_or(0.0);
            let y1 = attr_value(&attrs, "y1")
                .and_then(parse_svg_number)
                .unwrap_or(0.0);
            let x2 = attr_value(&attrs, "x2")
                .and_then(parse_svg_number)
                .unwrap_or(0.0);
            let y2 = attr_value(&attrs, "y2")
                .and_then(parse_svg_number)
                .unwrap_or(0.0);
            let style = inherited.apply_attrs(&attrs);
            shapes.push(SvgShape::Line {
                x1,
                y1,
                x2,
                y2,
                stroke: style.stroke,
                stroke_width: style.stroke_width,
                line_cap: style.line_cap,
            });
        } else if local.eq_ignore_ascii_case("rect")
            && let (Some(width), Some(height)) = (
                attr_value(&attrs, "width").and_then(parse_svg_number),
                attr_value(&attrs, "height").and_then(parse_svg_number),
            )
            && width > 0.0
            && height > 0.0
        {
            let x = attr_value(&attrs, "x")
                .and_then(parse_svg_number)
                .unwrap_or(0.0);
            let y = attr_value(&attrs, "y")
                .and_then(parse_svg_number)
                .unwrap_or(0.0);
            let rx_attr = attr_value(&attrs, "rx")
                .and_then(parse_svg_number)
                .filter(|&v| v > 0.0);
            let ry_attr = attr_value(&attrs, "ry")
                .and_then(parse_svg_number)
                .filter(|&v| v > 0.0);
            let radius = match (rx_attr, ry_attr) {
                (Some(rx), Some(ry)) => rx.min(ry),
                (Some(rx), None) => rx,
                (None, Some(ry)) => ry,
                (None, None) => 0.0,
            }
            .min(width * 0.5)
            .min(height * 0.5);
            let style = inherited.apply_attrs(&attrs);
            shapes.push(SvgShape::Rect {
                x,
                y,
                width,
                height,
                radius,
                fill: style.fill,
                stroke: style.stroke,
                stroke_width: style.stroke_width,
                line_cap: style.line_cap,
            });
        }
    }

    ParsedSvg {
        min_x,
        min_y,
        viewbox_w,
        viewbox_h,
        shapes,
    }
}

// ── Public Direct2D Rendering & NSH Element Helpers ──────────────────────────

fn paint_parsed_svg(parsed: &ParsedSvg, size: f32, ink: Hsla) -> Painter {
    if parsed.shapes.is_empty() {
        return Painter::new();
    }
    let scale = size / parsed.viewbox_h;
    let mut p = Painter::new().scale(scale, scale);
    if parsed.min_x != 0.0 || parsed.min_y != 0.0 {
        p = p.translate(-parsed.min_x, -parsed.min_y);
    }
    p = p.fill_color(ink).stroke_color(ink);

    for shape in &parsed.shapes {
        match shape {
            SvgShape::Path {
                path,
                fill,
                fill_rule,
                stroke,
                stroke_width,
                line_cap,
            } => {
                if *fill {
                    p = p.fill_path(path, *fill_rule);
                }
                if *stroke && *stroke_width > 0.0 {
                    p = p
                        .line_width(*stroke_width)
                        .line_cap(*line_cap)
                        .stroke_path(path);
                }
            }
            SvgShape::Circle {
                cx,
                cy,
                r,
                fill,
                stroke,
                stroke_width,
                line_cap,
            } => {
                let do_stroke = *stroke && *stroke_width > 0.0;
                if *fill || do_stroke {
                    p = p.begin_path().arc(*cx, *cy, *r, 0.0, TAU);
                    if *fill {
                        p = p.fill();
                    }
                    if do_stroke {
                        p = p.line_width(*stroke_width).line_cap(*line_cap).stroke();
                    }
                }
            }
            SvgShape::Line {
                x1,
                y1,
                x2,
                y2,
                stroke,
                stroke_width,
                line_cap,
            } => {
                if *stroke && *stroke_width > 0.0 {
                    p = p
                        .line_width(*stroke_width)
                        .line_cap(*line_cap)
                        .begin_path()
                        .move_to(*x1, *y1)
                        .line_to(*x2, *y2)
                        .stroke();
                }
            }
            SvgShape::Rect {
                x,
                y,
                width,
                height,
                radius,
                fill,
                stroke,
                stroke_width,
                line_cap,
            } => {
                let do_stroke = *stroke && *stroke_width > 0.0;
                if *fill || do_stroke {
                    let bounds = Bounds::new(
                        Point::new(px(*x), px(*y)),
                        Size::new(px(*width), px(*height)),
                    );
                    p = p.begin_path();
                    if *radius > 0.0 {
                        p = p.round_rect(bounds, px(*radius));
                    } else {
                        p = p.rect(bounds);
                    }
                    if *fill {
                        p = p.fill();
                    }
                    if do_stroke {
                        p = p.line_width(*stroke_width).line_cap(*line_cap).stroke();
                    }
                }
            }
        }
    }
    p
}

/// Paints `source` at `size` DIP height (and [`IconSource::width_for_size`] DIP width) in `ink`
/// onto a fresh Direct2D [`Painter`].
pub fn paint_icon(source: impl Into<IconSource>, size: f32, ink: Hsla) -> Painter {
    let source = source.into();
    if !size.is_finite() || size <= 0.0 {
        return Painter::new();
    }
    match source {
        IconSource::Svg(svg) => {
            let parsed = cached_svg(svg);
            paint_parsed_svg(&parsed, size, ink)
        }
        IconSource::Path {
            data,
            viewbox_w,
            viewbox_h,
        } => {
            let (_, vh) = sanitize_viewbox(viewbox_w, viewbox_h);
            let scale = size / vh;
            let path = cached_raw_path(data);
            Painter::new()
                .scale(scale, scale)
                .fill_color(ink)
                .fill_path(&path, FillRule::NonZero)
        }
    }
}

/// Renders an 18px-tall WinUI 3 navigation/inline icon in [`FluentColors::text_primary`].
pub fn icon(source: impl Into<IconSource>) -> impl IntoElement {
    icon_colored(source, FluentColors::text_primary())
}

/// Renders an 18px-tall WinUI 3 icon tinted with `color`.
pub fn icon_colored(source: impl Into<IconSource>, color: AdaptiveColor) -> impl IntoElement {
    icon_sized(source, 18.0, color)
}

/// Renders a WinUI 3 icon scaled proportionally from its `viewBox` height to `size` DIPs.
pub fn icon_sized(
    source: impl Into<IconSource>,
    size: f32,
    color: AdaptiveColor,
) -> impl IntoElement {
    let source = source.into();
    let width = source.width_for_size(size);

    let painter = canvas(move || paint_icon(source, size, resolve_color(color)))
        .w(px(width))
        .h(px(size))
        .pointer_events(PointerEvents::None);

    view()
        .w(px(width))
        .h(px(size))
        .flex_shrink(0.0)
        .items_center()
        .justify_center()
        .child(painter)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SQUARE_PATH_SVG: &str = r#"<svg viewBox="0 0 20 20" xmlns="http://www.w3.org/2000/svg"><path d="M2 2H18V18H2ZM6 6V14H14V6Z" fill-rule="evenodd" fill="currentColor"/></svg>"#;

    const WIDE_HDR_SVG: &str = r#"<svg viewBox="0 0 30 20" xmlns="http://www.w3.org/2000/svg"><path d="M1 4H5V16H1Z"/></svg>"#;

    const CROSSHAIR_SVG: &str = r#"<svg viewBox="0 0 20 20" fill="none" xmlns="http://www.w3.org/2000/svg">
        <circle cx="10" cy="10" r="5.9" stroke="currentColor" stroke-width="1.2"/>
        <line x1="10" y1="1.25" x2="10" y2="4.1" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/>
        <line x1="10" y1="15.9" x2="10" y2="18.75" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/>
        <line x1="1.25" y1="10" x2="4.1" y2="10" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/>
        <line x1="15.9" y1="10" x2="18.75" y2="10" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/>
        <circle cx="10" cy="10" r="1.85" fill="currentColor"/>
    </svg>"#;

    const COMMENTED_SINGLE_QUOTED_SVG: &str = "\u{FEFF}<?xml version='1.0' encoding='UTF-8'?>\n\
        <!-- Leading comment -->\n\
        <svg viewBox='-2 -4 24 24' fill='none' stroke='currentColor' stroke-width='1.5' stroke-linecap='square'>\n\
            <defs><path d='M0 0L20 20'/></defs>\n\
            <!-- Inner comment -->\n\
            <g fill='currentColor'>\n\
                <rect x='2' y='2' width='16' height='12' rx='2'></rect>\n\
            </g>\n\
        </svg>";

    #[test]
    fn single_path_20x20_with_evenodd_fill_rule() {
        let src: IconSource = SQUARE_PATH_SVG.into();
        assert_eq!(src, IconSource::svg(SQUARE_PATH_SVG));
        assert_eq!(src.viewbox_size(), (20.0, 20.0));
        assert_eq!(src.width_for_size(18.0), 18.0);

        let parsed = cached_svg(SQUARE_PATH_SVG);
        assert_eq!(parsed.min_x, 0.0);
        assert_eq!(parsed.min_y, 0.0);
        assert_eq!(parsed.shapes.len(), 1);
        match &parsed.shapes[0] {
            SvgShape::Path {
                fill,
                fill_rule,
                stroke,
                ..
            } => {
                assert!(*fill);
                assert_eq!(*fill_rule, FillRule::EvenOdd);
                assert!(!*stroke);
            }
            other => panic!("expected Path shape, got {other:?}"),
        }

        let _ = paint_icon(src, 18.0, Hsla::default());
    }

    #[test]
    fn non_square_viewbox_scales_width_proportionally() {
        let src = IconSource::svg(WIDE_HDR_SVG);
        assert_eq!(src.viewbox_size(), (30.0, 20.0));
        assert_eq!(src.width_for_size(18.0), 27.0);
        assert_eq!(src.width_for_size(20.0), 30.0);
        let _ = paint_icon(src, 18.0, Hsla::default());
    }

    #[test]
    fn mixed_stroked_circle_lines_and_filled_circle_svg() {
        let parsed = cached_svg(CROSSHAIR_SVG);
        assert_eq!((parsed.viewbox_w, parsed.viewbox_h), (20.0, 20.0));
        assert_eq!(parsed.shapes.len(), 6);

        match &parsed.shapes[0] {
            SvgShape::Circle {
                cx,
                cy,
                r,
                fill,
                stroke,
                stroke_width,
                ..
            } => {
                assert_eq!((*cx, *cy, *r), (10.0, 10.0, 5.9));
                assert!(!*fill, "outer reticle circle must be stroked only");
                assert!(*stroke);
                assert!((*stroke_width - 1.2).abs() < 1e-6);
            }
            other => panic!("expected outer Circle, got {other:?}"),
        }

        for line in &parsed.shapes[1..5] {
            match line {
                SvgShape::Line {
                    stroke,
                    stroke_width,
                    line_cap,
                    ..
                } => {
                    assert!(*stroke);
                    assert!((*stroke_width - 1.2).abs() < 1e-6);
                    assert_eq!(*line_cap, LineCap::Round);
                }
                other => panic!("expected Line, got {other:?}"),
            }
        }

        match &parsed.shapes[5] {
            SvgShape::Circle {
                cx,
                cy,
                r,
                fill,
                stroke,
                ..
            } => {
                assert_eq!((*cx, *cy, *r), (10.0, 10.0, 1.85));
                assert!(*fill, "center dot circle must be filled");
                assert!(!*stroke, "center dot circle must not be stroked");
            }
            other => panic!("expected center Circle, got {other:?}"),
        }

        let _ = paint_icon(CROSSHAIR_SVG, 16.0, Hsla::default());
    }

    #[test]
    fn raw_path_and_path_with_viewbox_constructors() {
        const RAW_D: &str = "M4 4L16 16";
        let square = IconSource::path(RAW_D);
        assert_eq!(square.viewbox_size(), (20.0, 20.0));
        assert_eq!(square.width_for_size(16.0), 16.0);

        let wide = IconSource::path_with_viewbox(RAW_D, 30.0, 20.0);
        assert_eq!(wide.viewbox_size(), (30.0, 20.0));
        assert_eq!(wide.width_for_size(18.0), 27.0);

        let invalid = IconSource::path_with_viewbox(RAW_D, -5.0, 0.0);
        assert_eq!(invalid.viewbox_size(), (20.0, 20.0));

        let _ = paint_icon(square, 18.0, Hsla::default());
        let _ = paint_icon(wide, 18.0, Hsla::default());

        let first = cached_raw_path(RAW_D);
        let second = cached_raw_path(RAW_D);
        assert!(Arc::ptr_eq(&first, &second));
    }

    #[test]
    fn xml_declaration_comments_single_quotes_and_malformed_inputs() {
        let parsed = cached_svg(COMMENTED_SINGLE_QUOTED_SVG);
        assert_eq!(parsed.min_x, -2.0);
        assert_eq!(parsed.min_y, -4.0);
        assert_eq!((parsed.viewbox_w, parsed.viewbox_h), (24.0, 24.0));
        assert_eq!(parsed.shapes.len(), 1, "<defs> must be ignored");
        match &parsed.shapes[0] {
            SvgShape::Rect {
                x,
                y,
                width,
                height,
                radius,
                fill,
                stroke,
                stroke_width,
                line_cap,
            } => {
                assert_eq!(
                    (*x, *y, *width, *height, *radius),
                    (2.0, 2.0, 16.0, 12.0, 2.0)
                );
                assert!(*fill);
                assert!(*stroke);
                assert_eq!(*stroke_width, 1.5);
                assert_eq!(*line_cap, LineCap::Square);
            }
            other => panic!("expected Rect, got {other:?}"),
        }
        let _ = paint_icon(COMMENTED_SINGLE_QUOTED_SVG, 20.0, Hsla::default());

        // Fallback to width/height when viewBox is omitted
        const WIDTH_HEIGHT_SVG: &str =
            r#"<svg width="24px" height="12px"><path d="M0 0H24V12H0Z"/></svg>"#;
        assert_eq!(
            IconSource::svg(WIDTH_HEIGHT_SVG).viewbox_size(),
            (24.0, 12.0)
        );
        assert_eq!(IconSource::svg(WIDTH_HEIGHT_SVG).width_for_size(18.0), 36.0);

        // Safe handling of empty and malformed inputs (never panics, falls back to 20×20)
        let malformed_cases: [&'static str; 6] = [
            "",
            "   ",
            "<!-- unclosed comment",
            "<?xml unclosed",
            "<svg viewBox=\"bad\"><path d=\"unterminated",
            "<><svg><circle cx=\"nan\" r=\"-3\"/><rect width=\"0\" height=\"5\"/><path/></svg>",
        ];
        for bad in malformed_cases {
            let src = IconSource::svg(bad);
            assert_eq!(src.viewbox_size(), (20.0, 20.0));
            assert_eq!(src.width_for_size(18.0), 18.0);
            let _ = paint_icon(src, 18.0, Hsla::default());
        }
    }

    #[test]
    fn repeated_lookups_hit_static_cache() {
        let first = cached_svg(CROSSHAIR_SVG);
        let second = cached_svg(CROSSHAIR_SVG);
        assert!(
            Arc::ptr_eq(&first, &second),
            "repeated cached_svg calls for the same &'static str must return the cached Arc"
        );

        let third = cached_svg(WIDE_HDR_SVG);
        assert!(!Arc::ptr_eq(&first, &third));
    }

    #[test]
    fn parse_svg_number_handles_multibyte_utf8_without_panic() {
        assert_eq!(parse_svg_number("10中"), None);
        assert_eq!(parse_svg_number("—"), None);
        assert_eq!(parse_svg_number("中px"), None);
        assert_eq!(parse_svg_number("12.5PX"), Some(12.5));

        const UTF8_ATTR_SVG: &str =
            r#"<svg width="10中" height="20"><circle cx="5" cy="5" r="—"/></svg>"#;
        let parsed = cached_svg(UTF8_ATTR_SVG);
        assert_eq!((parsed.viewbox_w, parsed.viewbox_h), (20.0, 20.0));
        assert!(parsed.shapes.is_empty());
        let _ = paint_icon(UTF8_ATTR_SVG, 18.0, Hsla::default());
    }

    #[test]
    fn closing_group_inside_defs_preserves_outer_group_style() {
        const NESTED_DEFS_GROUP_SVG: &str = r#"<svg fill="currentColor"><g stroke="currentColor"><defs><g><path d="M0 0h1v1z"/></g></defs><path d="M0 0h2v2z"/></g></svg>"#;
        let parsed = cached_svg(NESTED_DEFS_GROUP_SVG);
        assert_eq!(parsed.shapes.len(), 1, "path inside <defs> must be skipped");
        match &parsed.shapes[0] {
            SvgShape::Path { fill, stroke, .. } => {
                assert!(*fill, "outer <svg fill> must be preserved");
                assert!(
                    *stroke,
                    "outer <g stroke> must not be popped by </g> inside <defs>"
                );
            }
            other => panic!("expected Path shape, got {other:?}"),
        }
    }
}
