//! What boards and schematics have in common.
use crate::scene::{arc_through, Builder, Line, Picture};
use crate::sexpr::Node;
use crate::text::{Style, BOLD, ITALIC, MONO, SERIF};

/// Decodes a PNG or JPEG file. Also returns its pixels per inch, or 0.
pub type ImageSource<'f> = &'f dyn Fn(&[u8]) -> Option<Decoded>;

pub struct Decoded {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    /// The size of the original, which can be larger.
    pub original: [f64; 2],
    pub ppi: f64,
}

pub type Point = [f64; 2];

/// The style of a text, and whether it is hidden.
pub fn text_style(item: Node) -> (Style, bool) {
    let mut style = Style::default();
    let mut hidden = item.on("hide");
    let Some(effects) = item.find("effects") else { return (style, hidden) };
    hidden |= effects.on("hide");
    if let Some(font) = effects.find("font") {
        if let Some([h, w]) = font.point("size") {
            (style.height, style.width) = (h.abs(), w.abs());
        }
        style.pen = font.num_of("thickness").unwrap_or(0.0);
        style.bold = font.on("bold");
        style.italic = font.on("italic");
        style.spacing = font.num_of("line_spacing").unwrap_or(1.0).clamp(0.2, 5.0);
        if let Some(face) = font.value("face").filter(|f| !f.is_empty() && f != "KiCad Font") {
            style.face = Some(face_style(&face) | if style.bold { BOLD } else { 0 } | if style.italic { ITALIC } else { 0 });
        }
    }
    if let Some(justify) = effects.find("justify") {
        style.h = if justify.has("left") { -1 } else { justify.has("right") as i8 };
        style.v = if justify.has("top") { -1 } else { justify.has("bottom") as i8 };
        style.mirror = justify.has("mirror");
    }
    (style, hidden)
}

fn face_style(name: &str) -> u32 {
    let name = name.to_lowercase();
    let any = |words: &[&str]| words.iter().any(|w| name.contains(w));
    if any(&["mono", "courier", "consol", "menlo", "code"]) {
        MONO
    } else if any(&["times", "serif", "georgia", "garamond", "roman"]) && !name.contains("sans") {
        SERIF
    } else {
        0
    }
}

/// `(at x y angle)`
pub fn place(item: Node) -> Option<(Point, f64)> {
    let at = item.find("at")?;
    Some((at.pair()?, at.num(2).unwrap_or(0.0)))
}

/// The points in `(pts ...)`, with arcs in between.
pub fn points(item: Node) -> Vec<Point> {
    let mut out: Vec<Point> = Vec::new();
    for p in item.find("pts").into_iter().flat_map(|p| p.lists()) {
        match p.tag() {
            b"xy" => out.extend(p.pair()),
            b"arc" => {
                if let (Some(a), Some(m), Some(b)) = (p.point("start"), p.point("mid"), p.point("end")) {
                    out.extend(arc_through(a, m, b));
                }
            }
            _ => {}
        }
    }
    out
}

/// Width and style. Old files have only `(width 0.1)`.
pub fn stroke(item: Node) -> (f64, Line) {
    let source = item.find("stroke").unwrap_or(item);
    let style = match source.value("type").as_deref() {
        Some("dash") => Line::Dash,
        Some("dot") => Line::Dot,
        Some("dash_dot") => Line::DashDot,
        Some("dash_dot_dot") => Line::DashDotDot,
        _ => Line::Solid,
    };
    (source.num_of("width").unwrap_or(0.0), style)
}

pub fn picture(b: &mut Builder, layer: usize, item: Node, images: Option<ImageSource>) -> bool {
    let (Some(images), Some((at, _)), Some(data)) = (images, place(item), item.find("data")) else { return false };
    if !b.picture_room() || !b.go(200_000) {
        return false;
    }
    let mut bytes = Vec::new();
    let (mut bits, mut count) = (0u32, 0);
    for c in data.args().flat_map(|part| part.bytes()) {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        bits = bits << 6 | v as u32;
        count += 6;
        if count >= 8 {
            count -= 8;
            bytes.push((bits >> count) as u8);
        }
    }
    let Some(d) = images(&bytes) else { return false };
    if d.width == 0 || d.height == 0 || d.pixels.len() < d.width as usize * d.height as usize * 4 {
        return false;
    }
    let ppi = if (10.0..=10000.0).contains(&d.ppi) { d.ppi } else { 300.0 };
    let scale = item.num_of("scale").unwrap_or(1.0).abs().clamp(1e-3, 1e3) * 25.4 / ppi / 2.0;
    let (w, h) = (d.original[0] * scale, d.original[1] * scale);
    if !(w > 0.0 && h > 0.0 && w < 1e5 && h < 1e5) {
        return false;
    }
    let o = b.origin();
    let c = [at[0] - o[0], at[1] - o[1]];
    b.picture(layer, Picture {
        width: d.width,
        height: d.height,
        pixels: d.pixels,
        min: [(c[0] - w) as f32, (c[1] - h) as f32],
        max: [(c[0] + w) as f32, (c[1] + h) as f32],
    });
    true
}

/// The words and texts of an item, without a mark in front that is not one of them,
/// such as in `(fp_text locked user "A")` or `(property private "Name" "Value")`.
pub fn word<'a>(item: Node<'a>, n: usize) -> std::borrow::Cow<'a, str> {
    let marked = item.arg(0).is_some_and(|a| a.is_word() && matches!(a.bytes(), b"locked" | b"private"));
    let marked = marked && item.arg(1).is_some_and(|a| !a.is_list());
    item.arg_text(n + marked as usize)
}

/// Cells that are joined with their neighbor stay in the file, with a span of 0.
pub fn in_other_cell(cell: Node) -> bool {
    cell.find("span").is_some_and(|s| s.num(0) == Some(0.0) || s.num(1) == Some(0.0))
}

pub fn distance(a: Point, b: Point) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Longer texts are cut off anyway.
const MAX_EXPANDED: usize = 80_000;

/// Replaces `${NAME}` with what `value` knows.
pub fn expand(text: &str, value: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("${") {
        if out.len() > MAX_EXPANDED {
            return out;
        }
        let Some(end) = rest[start..].find('}').map(|n| n + start) else { break };
        out.push_str(&rest[..start]);
        match value(&rest[start + 2..end]) {
            Some(v) => out.push_str(&v),
            None => out.push_str(&rest[start..=end]),
        }
        rest = &rest[end + 1..];
    }
    out + rest
}
