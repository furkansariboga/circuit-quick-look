//! Boards and footprints.
use crate::camera::Rect;
use crate::common::{distance, expand, in_other_cell, picture, place, points, stroke, text_style, word, ImageSource, Point};
use crate::error::{Error, Lang};
use crate::fill::Rule;
use crate::scene::{arc_points, arc_through, bezier, cut, Builder, Color, Layer, Line, Scene, BACK, FRONT};
use crate::sexpr::Node;
use crate::text::{self, Fonts, Style};
use std::collections::HashMap;

pub struct Info {
    pub size: [f64; 2],
    pub copper: usize,
    pub footprints: usize,
    pub tracks: usize,
    pub vias: usize,
    pub pads: usize,
    pub nets: usize,
    /// Zones that the file has no copper for.
    pub unfilled: usize,
    pub unknown: usize,
}

const fn rgb(v: u32) -> Color {
    [(v >> 16) as u8, (v >> 8) as u8, v as u8, 255]
}
const fn pale(c: Color, alpha: u8) -> Color {
    [c[0], c[1], c[2], alpha]
}

const BACKGROUND: (Color, Color) = (rgb(0xeceef1), rgb(0x16181c));
const BASE: (Color, Color) = (rgb(0xffffff), rgb(0x22282f));
const GOLD: (Color, Color) = (rgb(0xc08a1e), rgb(0xd9ad45));
const VIA: (Color, Color) = (rgb(0x7d8894), rgb(0xa9b4bf));
/// For inner copper layers, one after another.
const INNER: [(u32, u32); 8] = [
    (0x3f8f3a, 0x6fbf5f), (0xb07a10, 0xd8a03a), (0x0f8f96, 0x45c4c9), (0xb0459a, 0xdc79c6),
    (0x6a6fd0, 0x9a9ef2), (0x8a8a1e, 0xc2c24e), (0xc0603a, 0xee9470), (0x4a7f6a, 0x86c0a8),
];

/// Levels of what does not belong to a side.
const LEVEL_BASE: i32 = -9000;
const LEVEL_PADS: i32 = 5000;
const LEVEL_VIAS: i32 = 5010;
const LEVEL_HOLES: i32 = 5020;
const LEVEL_TOP: i32 = 5500;
const LEVEL_EDGE: i32 = 6000;
const LEVEL_NUMBERS: i32 = 7000;

/// Parts of a copper layer, from the bottom to the top.
const ZONES: i32 = 0;
const TRACKS: i32 = 1;
const PADS: i32 = 2;
/// Letters that are left free in a painted box.
const GAPS: i32 = 3;

/// Moves and turns what is in a footprint.
#[derive(Clone, Copy)]
struct Frame {
    at: Point,
    sin: f64,
    cos: f64,
}

impl Frame {
    /// The angle is counterclockwise, in degrees.
    fn new(at: Point, angle: f64) -> Self {
        let (sin, cos) = angle.to_radians().sin_cos();
        Frame { at, sin, cos }
    }
    fn apply(&self, p: Point) -> Point {
        [self.at[0] + p[0] * self.cos + p[1] * self.sin, self.at[1] - p[0] * self.sin + p[1] * self.cos]
    }
    fn all(&self, mut points: Vec<Point>) -> Vec<Point> {
        for p in &mut points {
            *p = self.apply(*p);
        }
        points
    }
}

struct Board<'a, 'f> {
    b: Builder<'f>,
    layers: HashMap<String, usize>,
    /// The names of the copper layers of this board.
    copper: Vec<String>,
    user_names: HashMap<String, String>,
    base: usize,
    pads: usize,
    vias: usize,
    holes: usize,
    numbers: [usize; 2],
    zone_lines: usize,
    /// Filled areas, to be cut later, each with all batches that it is in.
    zones: Vec<(Vec<usize>, Vec<Vec<Point>>)>,
    outline: Vec<Vec<Point>>,
    properties: HashMap<String, String>,
    images: Option<ImageSource<'a>>,
    old: bool,
    footprint: bool,
    info: Info,
}

fn is_copper(name: &str) -> bool {
    name.ends_with(".Cu")
}

/// Colors, height from the inside to the outside, and whether it is shown at first.
fn look(name: &str, footprint: bool) -> (u32, u32, i32, bool) {
    let back = name.starts_with("B.");
    let kind = name.split_once('.').map_or(name, |n| n.1);
    match kind {
        "Cu" if back => (0x2f6fc4, 0x4a8fe0, 0, true),
        "Cu" => (0xc8372f, 0xd8504a, 0, true),
        "Adhes" | "Adhesive" => (0x8a5aa8, 0xb48ad0, 5, false),
        "Mask" if back => (0x1f8f86, 0x3fb5ab, 10, false),
        "Mask" => (0xa0469a, 0xc870c0, 10, false),
        "Paste" => (0x8f8f98, 0x9a9aa6, 15, false),
        "SilkS" | "Silkscreen" if back => (0x8a5fa8, 0xd3a7e4, 30, true),
        "SilkS" | "Silkscreen" => (0x2f8080, 0xf0eec4, 30, true),
        "Fab" if back => (0x5f6f98, 0x7f90c0, 40, footprint),
        "Fab" => (0x8f8a78, 0xb0ab98, 40, footprint),
        "CrtYd" | "Courtyard" => (0xc04fb0, 0xe070d0, 50, footprint),
        _ => match name {
            "Edge.Cuts" => (0x8a7a00, 0xe6d84a, 0, true),
            "Margin" => (0xc04fb0, 0xe070d0, 1, false),
            "Dwgs.User" => (0x6f7680, 0xaab2bc, 2, true),
            "Cmts.User" => (0x4a62b0, 0x8096e0, 3, true),
            "Eco1.User" => (0x3f8f5a, 0x6fc08a, 4, false),
            "Eco2.User" => (0xa8862a, 0xd8b45a, 5, false),
            _ => (0x7f7f8f, 0xa8a8bc, 6, false),
        },
    }
}

impl<'a, 'f> Board<'a, 'f> {
    fn new(origin: Point, fonts: Fonts<'f>, images: Option<ImageSource<'a>>, lang: Lang, footprint: bool, cancelled: &'f (dyn Fn() -> bool + Sync)) -> Self {
        let mut b = Builder::new(origin, fonts, cancelled);
        b.detail = 1.0;
        let mut own = |english: &str, turkish: &str, c: (Color, Color), level: i32, views: u8, visible: bool, listed: bool| {
            b.layer(Layer {
                name: lang.pick(english, turkish).into(),
                light: c.0,
                dark: c.1,
                visible,
                level,
                level_back: level,
                views,
                listed,
            })
        };
        let white = (rgb(0xffffff), rgb(0x101214));
        let base = own("Board", "Kart", BASE, LEVEL_BASE, FRONT | BACK, true, true);
        let pads = own("Through-hole pads", "Delikli pedler", GOLD, LEVEL_PADS, FRONT | BACK, true, true);
        let vias = own("Vias", "Vialar", VIA, LEVEL_VIAS, FRONT | BACK, true, true);
        let holes = own("Holes", "Delikler", BACKGROUND, LEVEL_HOLES, FRONT | BACK, true, true);
        let front = own("Front pad numbers", "Ön ped numaraları", white, LEVEL_NUMBERS, FRONT, true, true);
        let back = own("Back pad numbers", "Arka ped numaraları", white, LEVEL_NUMBERS, BACK, true, true);
        let lines = own("Zone outlines", "Bölge sınırları", (rgb(0x8a94a0), rgb(0x8a94a0)), LEVEL_TOP + 100, FRONT | BACK, false, true);
        let info = Info { size: [0.0; 2], copper: 0, footprints: 0, tracks: 0, vias: 0, pads: 0, nets: 0, unfilled: 0, unknown: 0 };
        Board {
            b,
            layers: HashMap::new(),
            copper: Vec::new(),
            user_names: HashMap::new(),
            base,
            pads,
            vias,
            holes,
            numbers: [front, back],
            zone_lines: lines,
            zones: Vec::new(),
            outline: Vec::new(),
            properties: HashMap::new(),
            images,
            old: false,
            footprint,
            info,
        }
    }

    fn layer(&mut self, name: &str) -> usize {
        if let Some(&known) = self.layers.get(name) {
            return known;
        }
        // A damaged file must not fill the list.
        if self.layers.len() > 200 {
            return self.zone_lines;
        }
        let (light, dark, height, visible) = look(name, self.footprint);
        let (mut colors, mut level, mut level_back) = ((rgb(light), rgb(dark)), LEVEL_EDGE + height, LEVEL_EDGE + height);
        if name.starts_with("F.") || name.starts_with("B.") {
            let outer = if is_copper(name) { 0 } else { LEVEL_TOP - 1000 };
            let (near, far) = (1000 + height + outer, -1000 - height);
            (level, level_back) = if name.starts_with("F.") { (near, far) } else { (far, near) };
        } else if is_copper(name) {
            let n = self.copper.iter().position(|c| c == name).unwrap_or(1) as i32;
            let (l, d) = INNER[(n - 1).max(0) as usize % INNER.len()];
            colors = (rgb(l), rgb(d));
            (level, level_back) = (500 - n.min(400), n.min(400));
        }
        let id = self.b.layer(Layer {
            name: self.user_names.get(name).cloned().unwrap_or_else(|| name.to_string()),
            light: colors.0,
            dark: colors.1,
            visible,
            level,
            level_back,
            views: FRONT | BACK,
            listed: true,
        });
        self.layers.insert(name.to_string(), id);
        id
    }

    /// The batch for lines, areas and texts on a layer.
    fn batch(&mut self, name: &str) -> usize {
        let layer = self.layer(name);
        self.b.batch(layer, TRACKS, None)
    }

    fn zone_batch(&mut self, name: &str) -> usize {
        let layer = self.layer(name);
        let (light, dark) = (self.b.layers[layer].light, self.b.layers[layer].dark);
        self.b.batch(layer, ZONES, Some((pale(light, 170), pale(dark, 165))))
    }

    fn pad_batch(&mut self, name: &str) -> usize {
        let layer = self.layer(name);
        let mix = |c: Color, to: f64| [0, 1, 2, 3].map(|k| if k == 3 { 255 } else { (c[k] as f64 * 0.72 + to * 0.28) as u8 });
        let (light, dark) = (self.b.layers[layer].light, self.b.layers[layer].dark);
        self.b.batch(layer, PADS, Some((mix(light, 0.0), mix(dark, 255.0))))
    }

    /// The layers that a list such as `(layers *.Cu F.Mask)` names.
    fn names(&self, list: Option<Node>) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut known: Vec<&[u8]> = Vec::new();
        for item in list.into_iter().flat_map(|l| l.args()).filter(|a| !a.is_list()).take(100) {
            if known.contains(&item.bytes()) {
                continue;
            }
            known.push(item.bytes());
            let name = item.text();
            match name.strip_prefix("*.").or(name.strip_prefix("F&B.")) {
                Some("Cu") if name.starts_with('*') && !self.copper.is_empty() => out.extend(self.copper.iter().cloned()),
                Some(kind) => out.extend([format!("F.{kind}"), format!("B.{kind}")]),
                None => out.push(name.into_owned()),
            }
        }
        // Once on each layer, also if the list has it twice, as in `*.Cu F.Cu`.
        let mut seen = std::collections::HashSet::new();
        out.retain(|n| seen.insert(n.clone()));
        out
    }

    fn layer_of(&self, item: Node) -> Vec<String> {
        // Only the first word is a name. `knockout` can follow.
        match item.find("layer").and_then(|l| l.arg(0)).filter(|a| !a.is_list()) {
            Some(name) if !name.bytes().contains(&b'*') && !name.bytes().contains(&b'&') => vec![name.text().into_owned()],
            Some(_) => self.names(item.find("layer")),
            None => self.names(item.find("layers")),
        }
    }

    // Lines, circles, polygons. In a footprint their names start with fp_, on a
    // board with gr_.
    fn graphic(&mut self, item: Node, kind: &str, frame: &Frame) {
        for name in self.layer_of(item) {
            if !self.b.go(10) {
                return;
            }
            let batch = self.batch(&name);
            let edge = name == "Edge.Cuts";
            self.shape(item, kind, frame, batch, false, edge);
        }
    }

    /// `width`: for the parts of a pad.
    fn shape(&mut self, item: Node, kind: &str, frame: &Frame, batch: usize, in_pad: bool, edge: bool) {
        let (mut width, style) = stroke(item);
        let solid = match item.find("fill") {
            Some(f) => {
                let word = f.value("type").unwrap_or_else(|| f.arg_text(0));
                matches!(&*word, "yes" | "solid" | "outline" | "")
            }
            None => kind == "poly" && (self.old || in_pad),
        };
        if width < 0.0 {
            width = 0.0;
        }
        let mut closed = false;
        let line: Vec<Point> = match kind {
            "line" => match (item.point("start"), item.point("end")) {
                (Some(a), Some(b)) => vec![a, b],
                _ => return,
            },
            "rect" => match (item.point("start"), item.point("end")) {
                (Some(a), Some(c)) => {
                    closed = true;
                    vec![a, [c[0], a[1]], c, [a[0], c[1]], a]
                }
                _ => return,
            },
            "circle" => match (item.point("center"), item.point("end")) {
                (Some(c), Some(e)) => {
                    let r = distance(c, e);
                    if solid && !edge {
                        self.b.disc(batch, frame.apply(c), r + width / 2.0);
                        return;
                    }
                    closed = true;
                    arc_points(c, r, 0.0, std::f64::consts::TAU)
                }
                _ => return,
            },
            "arc" => match (item.point("start"), item.point("mid"), item.point("end")) {
                (Some(a), Some(m), Some(b)) => arc_through(a, m, b),
                // Up to version 5: center, start of the arc, and its angle.
                (Some(c), None, Some(a)) => {
                    let sweep = item.num_of("angle").unwrap_or(0.0).clamp(-360.0, 360.0).to_radians();
                    arc_points(c, distance(c, a), (a[1] - c[1]).atan2(a[0] - c[0]), sweep)
                }
                _ => return,
            },
            "curve" => {
                let p = points(item);
                match p.as_slice() {
                    &[a, b, c, d, ..] => bezier([a, b, c, d]),
                    _ => return,
                }
            }
            _ => {
                let mut p = points(item);
                closed = true;
                p.extend(p.first().copied());
                p
            }
        };
        let line = frame.all(line);
        if line.is_empty() || !self.b.go(line.len()) {
            return;
        }
        if closed && solid && !edge {
            self.b.area(batch, std::slice::from_ref(&line), Rule::NonZero);
            if width > 0.0 {
                self.b.polyline(batch, &line, width);
            }
        } else {
            self.b.styled(batch, &line, width, style);
        }
        if edge && self.outline.len() < 100_000 {
            self.outline.push(line);
        }
    }

    fn expand(&self, text: &str) -> String {
        if !text.contains("${") {
            return text.into();
        }
        expand(text, &|name| {
            let own = match name {
                "REFERENCE" => "Reference",
                "VALUE" => "Value",
                other => other,
            };
            self.properties.get(own).cloned()
        })
    }

    /// `inside`: the frame of the footprint.
    fn text(&mut self, item: Node, content: &str, frame: &Frame, inside: bool) {
        let (mut style, hidden) = text_style(item);
        let Some((at, angle)) = place(item).filter(|_| !hidden) else { return };
        // The angle is that on the board, not relative to the footprint.
        style.angle = angle;
        if inside && !item.on("unlocked") {
            style.angle = upright(angle);
        }
        let content = self.expand(content);
        let knockout = item.find("layer").is_some_and(|l| l.has("knockout"));
        for name in self.layer_of(item) {
            let mut batch = self.batch(&name);
            if knockout && !content.is_empty() {
                // A painted box, and the letters are free in it.
                let corners = text::frame(&mut self.b.fonts, &content, frame.apply(at), &style);
                let [a, b, c, d] = corners;
                // It goes together with its letters where they are too small.
                self.b.vertices(batch, &[a, b, c, a, c, d], style.height);
                let layer = self.layer(&name);
                batch = self.b.batch(layer, GAPS, Some(BASE));
            }
            if let Some(cache) = item.find("render_cache").filter(|_| !inside && style.face.is_some()) {
                let mut any = false;
                for polygon in cache.all("polygon") {
                    if !self.b.go(10) {
                        return;
                    }
                    let contours: Vec<Vec<Point>> =
                        polygon.all("pts").map(|p| p.all("xy").filter_map(|xy| xy.pair()).collect()).collect();
                    any |= !contours.is_empty();
                    self.b.area_with_detail(batch, &contours, Rule::EvenOdd, style.height);
                }
                if any {
                    continue;
                }
            }
            text::draw(&mut self.b, batch, &content, frame.apply(at), &style);
        }
    }

    fn text_box(&mut self, item: Node, content: &str, frame: &Frame) {
        let corners = match (item.point("start"), item.point("end")) {
            (Some(a), Some(c)) => vec![a, [c[0], a[1]], c, [a[0], c[1]]],
            _ => points(item),
        };
        if corners.len() != 4 {
            return;
        }
        let corners = frame.all(corners);
        let (mut style, hidden) = text_style(item);
        if hidden {
            return;
        }
        style.angle = item.num_of("angle").unwrap_or(0.0);
        let c = [(corners[0][0] + corners[2][0]) / 2.0, (corners[0][1] + corners[2][1]) / 2.0];
        let turned = Frame::new([0.0; 2], -style.angle);
        let local: Vec<Point> = corners.iter().map(|p| turned.apply([p[0] - c[0], p[1] - c[1]])).collect();
        let half = [0, 1].map(|k| local.iter().fold(0.0f64, |m, p| m.max(p[k].abs())));
        let margin = item.num_of("margins").unwrap_or(style.height * 0.75).clamp(0.0, half[0].min(half[1]));
        let content = self.expand(content);
        let wrapped = text::wrap(&mut self.b.fonts, &content, &style, 2.0 * (half[0] - margin));
        let side = style.h as f64 * if style.mirror { -1.0 } else { 1.0 };
        let at = Frame::new(c, style.angle).apply([side * (half[0] - margin), style.v as f64 * (half[1] - margin)]);
        for name in self.layer_of(item) {
            let batch = self.batch(&name);
            text::draw(&mut self.b, batch, &wrapped, at, &style);
            if item.find("border").is_none_or(|b| b.arg_text(0) == "yes") {
                let (width, line) = stroke(item);
                let mut closed = corners.clone();
                closed.push(corners[0]);
                if width > 0.0 {
                    self.b.styled(batch, &closed, width, line);
                }
            }
        }
    }

    fn dimension(&mut self, item: Node, frame: &Frame) {
        let old = item.num_of("width");
        let style = item.find("style").unwrap_or(item);
        let width = old.or(style.num_of("thickness")).unwrap_or(0.1);
        let mut lines: Vec<Vec<Point>> = Vec::new();
        let arrow = style.num_of("arrow_length").unwrap_or(1.27).clamp(0.0, 100.0);
        let head = |tip: Point, from: Point, lines: &mut Vec<Vec<Point>>| {
            let l = distance(tip, from);
            if l > 1e-9 {
                let d = [(from[0] - tip[0]) / l * arrow, (from[1] - tip[1]) / l * arrow];
                for s in [0.46f64, -0.46] {
                    let (sin, cos) = s.sin_cos();
                    lines.push(vec![tip, [tip[0] + d[0] * cos - d[1] * sin, tip[1] + d[0] * sin + d[1] * cos]]);
                }
            }
        };
        if old.is_some() {
            lines.extend(item.lists().map(points).filter(|p| p.len() > 1));
        } else if let &[p, q, ..] = points(item).as_slice() {
            let height = item.num_of("height").unwrap_or(0.0);
            let beyond = style.num_of("extension_height").unwrap_or(0.0).abs();
            match item.value("type").as_deref() {
                Some("center") => {
                    let d = [q[0] - p[0], q[1] - p[1]];
                    lines.push(vec![[p[0] - d[0], p[1] - d[1]], q]);
                    lines.push(vec![[p[0] + d[1], p[1] - d[0]], [p[0] - d[1], p[1] + d[0]]]);
                }
                Some("leader") => {
                    lines.push(vec![p, q]);
                    head(p, q, &mut lines);
                }
                Some("radial") => {
                    let l = distance(p, q).max(1e-9);
                    let n = item.num_of("leader_length").unwrap_or(0.0) / l;
                    lines.push(vec![q, [q[0] + (q[0] - p[0]) * n, q[1] + (q[1] - p[1]) * n]]);
                    head(q, [2.0 * q[0] - p[0], 2.0 * q[1] - p[1]], &mut lines);
                }
                kind => {
                    let (a, b) = if kind == Some("orthogonal") {
                        if item.num_of("orientation").unwrap_or(0.0) == 0.0 {
                            ([p[0], p[1] + height], [q[0], p[1] + height])
                        } else {
                            ([p[0] + height, p[1]], [p[0] + height, q[1]])
                        }
                    } else {
                        let l = distance(p, q).max(1e-9);
                        let n = [-(q[1] - p[1]) / l * height, (q[0] - p[0]) / l * height];
                        ([p[0] + n[0], p[1] + n[1]], [q[0] + n[0], q[1] + n[1]])
                    };
                    lines.push(vec![a, b]);
                    head(a, b, &mut lines);
                    head(b, a, &mut lines);
                    for (from, to) in [(p, a), (q, b)] {
                        let l = distance(from, to).max(1e-9);
                        let end = [to[0] + (to[0] - from[0]) / l * beyond, to[1] + (to[1] - from[1]) / l * beyond];
                        lines.push(vec![from, end]);
                    }
                }
            }
        }
        for name in self.layer_of(item) {
            let batch = self.batch(&name);
            for l in &lines {
                if !self.b.go(l.len()) {
                    return;
                }
                self.b.polyline(batch, &frame.all(l.clone()), width.clamp(0.0, 10.0));
            }
        }
        if let Some(t) = item.find("gr_text").or(item.find("fp_text")) {
            self.text(t, &word(t, 0), frame, false);
        }
    }

    fn zone(&mut self, item: Node, frame: &Frame) {
        let names = self.layer_of(item);
        let filled: Vec<Node> = item.all("filled_polygon").collect();
        let min = item.num_of("min_thickness").unwrap_or(0.0).clamp(0.0, 10.0);
        // Old fills are only complete with a line around them.
        let thick = self.old || item.find("filled_areas_thickness").is_some_and(|t| t.arg_text(0) == "yes");
        for f in &filled {
            let own = self.names(f.find("layer"));
            let contour = frame.all(points(*f));
            if !self.b.go(contour.len()) {
                return;
            }
            let mut batches = Vec::new();
            for name in if own.is_empty() { &names } else { &own } {
                let batch = self.zone_batch(name);
                if thick && min > 0.0 {
                    let mut line = contour.clone();
                    line.extend(contour.first());
                    self.b.polyline(batch, &line, min);
                }
                batches.push(batch);
            }
            self.zones.push((batches, vec![contour]));
        }
        for s in item.all("fill_segments") {
            for name in &names {
                if !self.b.go(1000) {
                    return;
                }
                let batch = self.zone_batch(name);
                for pair in frame.all(points(s)).chunks(2) {
                    self.b.polyline(batch, pair, min);
                }
            }
        }
        let keepout = item.find("keepout").is_some();
        if filled.is_empty() && item.find("fill_segments").is_none() && !keepout && !names.is_empty() {
            self.info.unfilled += 1;
        }
        let batch = self.b.batch(self.zone_lines, 0, None);
        for outline in item.all("polygon") {
            let mut line = frame.all(points(outline));
            if !self.b.go(line.len()) {
                return;
            }
            line.extend(line.first().copied());
            self.b.styled(batch, &line, 0.0, Line::Solid);
        }
    }

    fn hole(&mut self, at: Point, drill: [f64; 2], angle: f64, plated: bool) {
        let [w, h] = drill;
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let r = w.min(h) / 2.0;
        let f = Frame::new(at, angle);
        let (a, b) = if w > h { ([r - w / 2.0, 0.0], [w / 2.0 - r, 0.0]) } else { ([0.0, r - h / 2.0], [0.0, h / 2.0 - r]) };
        let (a, b) = (f.apply(a), f.apply(b));
        let batch = self.b.batch(self.holes, 1, None);
        if !plated {
            // Has no copper around it, so it needs a line to be seen.
            let edge = self.b.batch(self.holes, 0, Some((rgb(0x8a94a0), rgb(0x7a848f))));
            self.b.line(edge, a, b, 2.0 * r);
            self.b.line(batch, a, b, (2.0 * r - 0.08).max(r));
            return;
        }
        self.b.line(batch, a, b, 2.0 * r);
    }

    fn pad(&mut self, item: Node, frame: &Frame) {
        let Some((at, angle)) = place(item) else { return };
        let number = item.arg_text(0).into_owned();
        let kind = item.arg_text(1).into_owned();
        self.info.pads += 1;
        let at = frame.apply(at);
        // Like that of a text, the angle is the one on the board.
        let own = Frame::new(at, angle);
        let size = item.point("size").unwrap_or([0.0; 2]).map(f64::abs);
        let drill = item.find("drill");
        let offset = drill.and_then(|d| d.point("offset")).unwrap_or([0.0; 2]);
        let hole = drill.and_then(|d| {
            let n: Vec<f64> = d.args().filter_map(Node::number).take(2).collect();
            let w = *n.first()?;
            Some([w, *n.get(1).unwrap_or(&w)])
        });
        let mut layers = self.names(item.find("layers"));
        let through = kind == "thru_hole";
        if through && layers.iter().any(|l| is_copper(l)) {
            layers.retain(|l| !is_copper(l));
            layers.push(String::new());
        }
        // A hole that is as large as its pad has no copper.
        let bare = kind == "np_thru_hole" && hole.is_some_and(|h| h[0] >= size[0] - 1e-6 && h[1] >= size[1] - 1e-6);
        let center = Frame { at: own.apply(offset), ..own };
        if !bare {
            for name in &layers {
                if !self.b.go(10) {
                    return;
                }
                let batch = if name.is_empty() { self.b.batch(self.pads, 0, None) } else { self.pad_batch(name) };
                self.pad_shape(item, &item.arg_text(2), size, &center, batch, true);
            }
        }
        if let Some(h) = hole.filter(|_| kind.contains("thru_hole")) {
            self.hole(at, h, angle, kind == "thru_hole" || !bare);
        }
        if number.is_empty() || bare {
            return;
        }
        // As large as it fits, along the longer side.
        let [mut w, mut h] = size;
        let mut turn = angle;
        if h > w * 1.05 {
            (w, h) = (h, w);
            turn += 90.0;
        }
        if let (Some(d), true) = (hole, through) {
            // Inside of the hole, where nothing is in the way.
            (w, h) = (w.min(d[0].max(d[1])).max(w * 0.5), h.min(d[0].min(d[1])).max(h * 0.5));
        }
        let mut style = Style { angle: upright(turn), ..Style::default() };
        let measured = text::measure(&mut self.b.fonts, &number, &style);
        let fit = (h * 0.62).min(w * 0.86 / (measured[0] / style.width).max(0.3)).min(1.6);
        if fit < 0.01 {
            return;
        }
        (style.height, style.width, style.pen) = (fit, fit, fit / 7.0);
        let sides = [through || layers.iter().any(|l| l == "F.Cu"), through || layers.iter().any(|l| l == "B.Cu")];
        for (side, _) in sides.iter().enumerate().filter(|s| *s.1) {
            style.mirror = side == 1;
            if side == 1 && style.angle > 89.999 {
                style.angle -= 180.0;
            }
            // On a copper pad the number is on its color; in a hole it is on the background.
            let colors = if through { Some((rgb(0x4a525c), rgb(0xd5dbe2))) } else { None };
            let batch = self.b.batch(self.numbers[side], through as i32, colors);
            text::draw(&mut self.b, batch, &number, if through { at } else { center.at }, &style);
        }
    }

    fn pad_shape(&mut self, item: Node, shape: &str, size: [f64; 2], f: &Frame, batch: usize, primitives: bool) {
        let [w, h] = size;
        let (x, y) = (w / 2.0, h / 2.0);
        let q = |p: Point| f.apply(p);
        match shape {
            "circle" => self.b.disc(batch, f.at, x),
            "oval" => {
                let r = x.min(y);
                self.b.line(batch, q([r - x, r - y]), q([x - r, y - r]), 2.0 * r);
            }
            "trapezoid" => {
                let [dx, dy] = item.point("rect_delta").unwrap_or([0.0; 2]).map(|d| d / 2.0);
                self.b.quad(batch, [q([-x - dy, y + dx]), q([x + dy, y - dx]), q([x - dy, -y + dx]), q([-x + dy, -y - dx])]);
            }
            "roundrect" => {
                let short = w.min(h);
                let r = (item.num_of("roundrect_rratio").unwrap_or(0.25).clamp(0.0, 0.5) * short).max(0.0);
                let cut = item.num_of("chamfer_ratio").unwrap_or(0.0).clamp(0.0, 0.5) * short;
                let chamfer = item.find("chamfer");
                let has = |name: &str| cut > 0.0 && chamfer.is_some_and(|c| c.has(name));
                if chamfer.is_none() || cut == 0.0 {
                    // A smaller rectangle with a thick line around it.
                    let (a, c) = (x - r, y - r);
                    let corners = [q([-a, -c]), q([a, -c]), q([a, c]), q([-a, c])];
                    self.b.quad(batch, corners);
                    if r > 0.0 {
                        for i in 0..4 {
                            self.b.line(batch, corners[i], corners[(i + 1) % 4], 2.0 * r);
                        }
                    }
                    return;
                }
                let mut p: Vec<Point> = Vec::new();
                let quarter = std::f64::consts::FRAC_PI_2;
                for (name, sx, sy, start) in [
                    ("top_left", -1.0, -1.0, 2.0 * quarter),
                    ("top_right", 1.0, -1.0, 3.0 * quarter),
                    ("bottom_right", 1.0, 1.0, 0.0),
                    ("bottom_left", -1.0, 1.0, quarter),
                ] {
                    if has(name) {
                        let (a, b) = ([sx * x, sy * (y - cut)], [sx * (x - cut), sy * y]);
                        p.extend(if sx * sy > 0.0 { [a, b] } else { [b, a] });
                    } else {
                        p.extend(arc_points([sx * (x - r), sy * (y - r)], r, start, quarter));
                    }
                }
                // The corners on the way around: each second pair is turned.
                self.b.area(batch, &[f.all(p)], Rule::NonZero);
            }
            "custom" => {
                let anchor = item.find("options").and_then(|o| o.value("anchor")).unwrap_or("circle".into()).into_owned();
                let round = anchor != "rect";
                self.pad_shape(item, if round { "circle" } else { "rect" }, size, f, batch, false);
                for p in item.find("primitives").filter(|_| primitives).into_iter().flat_map(|p| p.lists()) {
                    if !self.b.go(10) {
                        return;
                    }
                    let tag = String::from_utf8_lossy(p.tag()).into_owned();
                    match tag.strip_prefix("gr_") {
                        Some("bbox") | None if tag != "bezier" => {}
                        kind => self.shape(p, kind.unwrap_or("curve"), f, batch, true, false),
                    }
                }
            }
            _ => self.b.quad(batch, [q([-x, -y]), q([x, -y]), q([x, y]), q([-x, y])]),
        }
    }

    fn footprint(&mut self, item: Node, in_file: bool) {
        self.info.footprints += 1;
        let (at, angle) = if in_file { ([0.0; 2], 0.0) } else { place(item).unwrap_or(([0.0; 2], 0.0)) };
        let frame = Frame::new(at, angle);
        // Unlike all other parts, zones are at their places on the board.
        let on_board = Frame::new([0.0; 2], 0.0);
        self.properties.clear();
        for p in item.all("property") {
            self.properties.insert(word(p, 0).into_owned(), word(p, 1).into_owned());
        }
        for (word, name) in [("reference", "Reference"), ("value", "Value")] {
            if let Some(t) = item.all("fp_text").find(|t| crate::common::word(*t, 0) == word) {
                self.properties.insert(name.into(), crate::common::word(t, 1).into_owned());
            }
        }
        for part in item.lists() {
            if !self.b.go(10) {
                return;
            }
            match part.tag() {
                b"pad" => self.pad(part, &frame),
                b"fp_text" => self.text(part, &word(part, 1), &frame, true),
                // From version 8 on, reference and value are properties.
                b"property" if part.find("layer").is_some() => self.text(part, &word(part, 1), &frame, true),
                b"fp_text_box" => self.text_box(part, &word(part, 0), &frame),
                b"zone" => self.zone(part, &on_board),
                b"dimension" => self.dimension(part, &frame),
                b"image" if in_file => {
                    self.image(part);
                }
                b"model" => {}
                tag => {
                    if let Some(kind) = tag.strip_prefix(b"fp_") {
                        self.graphic(part, &String::from_utf8_lossy(kind), &frame);
                    }
                }
            }
        }
        self.properties.clear();
    }

    fn image(&mut self, item: Node) {
        let name = self.layer_of(item).into_iter().next().unwrap_or("Dwgs.User".into());
        let layer = self.layer(&name);
        if !picture(&mut self.b, layer, item, self.images) {
            self.info.unknown += 1;
        }
    }

    fn via(&mut self, item: Node) {
        let Some((at, _)) = place(item) else { return };
        self.info.vias += 1;
        let size = item.num_of("size").unwrap_or(0.6).abs();
        let batch = self.b.batch(self.vias, 0, None);
        self.b.disc(batch, at, size / 2.0);
        let drill = item.num_of("drill").unwrap_or(size / 2.0).abs();
        self.hole(at, [drill; 2], 0.0, true);
    }

    fn track(&mut self, item: Node) {
        let (Some(a), Some(b)) = (item.point("start"), item.point("end")) else { return };
        self.info.tracks += 1;
        let width = item.num_of("width").unwrap_or(0.0).abs();
        let middle = item.point("mid").filter(|_| item.tag() == b"arc");
        for name in self.layer_of(item) {
            let batch = self.batch(&name);
            match middle {
                Some(m) => self.b.polyline(batch, &arc_through(a, m, b), width),
                None => self.b.line(batch, a, b, width),
            }
        }
    }

    fn board_item(&mut self, item: Node) {
        let frame = Frame::new([0.0; 2], 0.0);
        match item.tag() {
            b"footprint" | b"module" => self.footprint(item, false),
            b"segment" | b"arc" => self.track(item),
            b"via" => self.via(item),
            b"zone" => self.zone(item, &frame),
            b"gr_text" => self.text(item, &word(item, 0), &frame, false),
            b"gr_text_box" => self.text_box(item, &word(item, 0), &frame),
            b"table" => {
                for cell in item.find("cells").into_iter().flat_map(|c| c.lists()) {
                    if !self.b.go(10) {
                        return;
                    }
                    if in_other_cell(cell) {
                        continue;
                    }
                    self.text_box(cell, &cell.arg_text(0), &frame);
                }
            }
            b"dimension" => self.dimension(item, &frame),
            b"image" => self.image(item),
            b"barcode" | b"target" => self.info.unknown += 1,
            tag => {
                if let Some(kind) = tag.strip_prefix(b"gr_") {
                    self.graphic(item, &String::from_utf8_lossy(kind), &frame);
                }
            }
        }
    }

    /// Joins the lines on Edge.Cuts to closed contours. Empty if one stays open.
    fn contours(&mut self) -> Vec<Vec<Point>> {
        const NEAR: f64 = 0.02;
        let mut parts: Vec<Vec<Point>> = std::mem::take(&mut self.outline);
        parts.retain(|p| p.len() > 1 && (p.len() > 2 || distance(p[0], p[1]) > 1e-9));
        let mut out = Vec::new();
        // The ends, in a grid, to find neighbors.
        let cell = |p: Point| ((p[0] / NEAR).round() as i64, (p[1] / NEAR).round() as i64);
        // First how many of a place are known to be used.
        let mut ends: HashMap<(i64, i64), (usize, Vec<usize>)> = HashMap::new();
        for (i, p) in parts.iter().enumerate() {
            ends.entry(cell(p[0])).or_default().1.push(i);
            ends.entry(cell(p[p.len() - 1])).or_default().1.push(i);
        }
        let mut used = vec![false; parts.len()];
        for i in 0..parts.len() {
            if used[i] {
                continue;
            }
            used[i] = true;
            let mut line = parts[i].clone();
            loop {
                let end = line[line.len() - 1];
                if line.len() > 2 && distance(line[0], end) <= NEAR {
                    break;
                }
                let (cx, cy) = cell(end);
                let near = (-1..=1).flat_map(|x| (-1..=1).map(move |y| (cx + x, cy + y)));
                let watch = &mut self.b.watch;
                let next = near.into_iter().find_map(|c| {
                    let (start, list) = ends.get_mut(&c)?;
                    while list.get(*start).is_some_and(|&k| used[k]) {
                        *start += 1;
                    }
                    list[*start..].iter().take_while(|_| watch.go(1)).copied().filter(|&k| !used[k]).find_map(|k| {
                        let p = &parts[k];
                        let (first, last) = (distance(p[0], end), distance(p[p.len() - 1], end));
                        (first.min(last) <= NEAR).then_some((k, last < first))
                    })
                });
                let Some((k, reversed)) = next else { return Vec::new() };
                used[k] = true;
                if reversed {
                    line.extend(parts[k].iter().rev().skip(1));
                } else {
                    line.extend(parts[k].iter().skip(1));
                }
            }
            out.push(line);
        }
        out
    }

    fn finish(mut self) -> Result<(Scene, Info), Error> {
        let zones = std::mem::take(&mut self.zones);
        self.b.check()?;
        let (batches, areas): (Vec<Vec<usize>>, Vec<Vec<Vec<Point>>>) = zones.into_iter().unzip();
        let made = cut(&areas, self.b.origin(), &self.b.watch);
        for ((batches, area), vertices) in batches.into_iter().zip(&areas).zip(made) {
            // So much, that it looks at the clock.
            self.b.go(200_000);
            for batch in batches {
                self.b.add_filled(batch, &vertices, area);
            }
        }
        self.b.check()?;
        let mut board = Rect::EMPTY;
        for &p in self.outline.iter().flatten() {
            board.add(p, 0.0);
        }
        let contours = self.contours();
        if !contours.is_empty() {
            let batch = self.b.batch(self.base, 0, None);
            self.b.area(batch, &contours, Rule::EvenOdd);
        }
        if self.info.unfilled > 0 {
            self.b.layers[self.zone_lines].visible = true;
        }
        self.info.size = board.size();
        // A footprint can have only a part of the outline.
        let mut bounds = board;
        if bounds.is_empty() || self.footprint {
            bounds = self.b.visible_bounds();
        }
        if !bounds.is_empty() && bounds.size()[0].max(bounds.size()[1]) < 0.01 {
            bounds.add(bounds.center(), 1.0);
        }
        Ok((self.b.finish(BACKGROUND, bounds, true)?, self.info))
    }
}

/// A text that can be read from below or from the right.
fn upright(angle: f64) -> f64 {
    let a = angle.rem_euclid(180.0);
    if a > 90.0 {
        a - 180.0
    } else {
        a
    }
}

fn first_point(root: Node) -> Point {
    root.lists().filter(|n| !matches!(n.tag(), b"setup" | b"title_block")).find_map(|n| n.point("at").or_else(|| n.point("start"))).unwrap_or([0.0; 2])
}

pub fn read<'a, 'f>(
    root: Node,
    fonts: Fonts<'f>,
    images: Option<ImageSource<'a>>,
    lang: Lang,
    cancelled: &'f (dyn Fn() -> bool + Sync),
) -> Result<(Scene, Info), Error> {
    let is_board = root.tag() == b"kicad_pcb";
    let origin = if is_board { first_point(root) } else { [0.0; 2] };
    let mut board = Board::new(origin, fonts, images, lang, !is_board, cancelled);
    let version = root.num_of("version");
    // Files without a version are footprints from before version 6.
    let raw_version: f64 = root.find("version").and_then(|v| v.arg(0)).and_then(|v| std::str::from_utf8(v.bytes()).ok()?.parse().ok()).unwrap_or(0.0);
    board.old = version.unwrap_or(raw_version) < 20200000.0;
    if is_board {
        let mut copper = Vec::new();
        for l in root.find("layers").into_iter().flat_map(|l| l.lists()).take(200) {
            // The number is the first word of each entry.
            let name = l.arg_text(0).into_owned();
            if let Some(user) = l.arg(2).filter(|u| !u.is_list() && u.bytes() != b"hide") {
                board.user_names.insert(name.clone(), user.text().into_owned());
            }
            if is_copper(&name) {
                copper.push(name);
            }
        }
        // From the front to the back. The numbers are in different orders.
        copper.sort_by_key(|n| match n.as_str() {
            "F.Cu" => 0,
            "B.Cu" => 1000,
            other => other.trim_start_matches("In").trim_end_matches(".Cu").parse().unwrap_or(500),
        });
        board.info.copper = copper.len();
        for name in &copper {
            board.copper = copper.clone();
            board.layer(name);
        }
        board.info.nets = root.all("net").filter(|n| !n.arg_text(1).is_empty()).count();
        for item in root.lists() {
            if !board.b.go(10) {
                break;
            }
            board.board_item(item);
        }
    } else {
        board.copper = vec!["F.Cu".into(), "B.Cu".into()];
        board.footprint(root, true);
    }
    board.finish()
}
