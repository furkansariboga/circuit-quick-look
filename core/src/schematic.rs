//! Schematics and symbol libraries.
use crate::camera::Rect;
use crate::common::{expand, in_other_cell, picture, place, points, stroke, text_style, word, ImageSource, Point};
use crate::error::{Error, Lang};
use crate::fill::Rule;
use crate::scene::{arc_points, arc_through, bezier, Builder, Color, Layer, Scene, FRONT};
use crate::sexpr::{Node, Tree};
use crate::text::{self, Fonts, Style};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

pub struct Info {
    pub size: [f64; 2],
    pub symbols: usize,
    pub wires: usize,
    pub sheets: usize,
    pub pins: usize,
    pub units: usize,
    pub unknown: usize,
}

const fn rgb(v: u32) -> Color {
    [(v >> 16) as u8, (v >> 8) as u8, v as u8, 255]
}
const fn two(light: u32, dark: u32) -> (Color, Color) {
    (rgb(light), rgb(dark))
}

const PAGE: (Color, Color) = two(0xffffff, 0x20252b);
const AROUND: (Color, Color) = two(0xd9dde2, 0x121417);
const FRAME: (Color, Color) = two(0x8a94a0, 0x5f6974);
const OUTLINE: (Color, Color) = two(0xa03028, 0xe08a7c);
const BODY: (Color, Color) = two(0xfff6cf, 0x37352a);
const PIN: (Color, Color) = two(0xa03028, 0xe08a7c);
const NUMBER: (Color, Color) = two(0x9a4a42, 0xc9857a);
const NAME: (Color, Color) = two(0x0f6e78, 0x6fc6cf);
const FIELD: (Color, Color) = two(0x0f6e78, 0x7fd0d8);
const WIRE: (Color, Color) = two(0x128a3a, 0x55cf7c);
const BUS: (Color, Color) = two(0x1b4fb0, 0x78a6ff);
const LABEL: (Color, Color) = two(0x202428, 0xe4e8ec);
const GLOBAL: (Color, Color) = two(0xb02020, 0xff8f85);
const HIERARCHICAL: (Color, Color) = two(0x7a5a10, 0xe0bd62);
const SHEET: (Color, Color) = two(0x7b3f94, 0xcf9be6);
const SHEET_FILL: (Color, Color) = two(0xfbf5fd, 0x2c2632);
const TEXT: (Color, Color) = two(0x2b4aa8, 0x92a9f5);
const CROSS: (Color, Color) = two(0x1b4fb0, 0x78a6ff);

/// Lines without a width have this one.
const THIN: f64 = 0.1524;
const BUS_WIDTH: f64 = 0.3048;

struct Drawing<'a, 'f> {
    b: Builder<'f>,
    images: Option<ImageSource<'a>>,
    page: usize,
    symbols: usize,
    pins: usize,
    fields: usize,
    wires: usize,
    labels: usize,
    sheets: usize,
    notes: usize,
    /// The colors that the file has chosen itself.
    colors: HashMap<Color, i32>,
    info: Info,
}

/// From a symbol, where y points up, to the page: columns of x and y, and a shift.
#[derive(Clone, Copy)]
struct Placement {
    x: Point,
    y: Point,
    at: Point,
}

impl Placement {
    fn new(at: Point, angle: f64, mirror: &str) -> Self {
        let (s, c) = angle.to_radians().sin_cos();
        let (s, c) = (s.round(), c.round()); // only quarters of a turn exist
        let (mut x, mut y) = ([c, -s], [-s, -c]);
        if mirror == "y" {
            (x[0], y[0]) = (-x[0], -y[0]);
        } else if mirror == "x" {
            (x[1], y[1]) = (-x[1], -y[1]);
        }
        Placement { x, y, at }
    }
    fn direction(&self, d: Point) -> Point {
        [self.x[0] * d[0] + self.y[0] * d[1], self.x[1] * d[0] + self.y[1] * d[1]]
    }
    fn apply(&self, p: Point) -> Point {
        let d = self.direction(p);
        [self.at[0] + d[0], self.at[1] + d[1]]
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Filled {
    No,
    Line,
    Body,
    Own(Color),
}

fn filled(item: Node) -> Filled {
    let Some(f) = item.find("fill") else { return Filled::No };
    match f.value("type").as_deref() {
        Some("outline") => Filled::Line,
        Some("background") => Filled::Body,
        Some("color") | None => own_color(f).map_or(Filled::No, Filled::Own),
        _ => Filled::No,
    }
}

/// `(color r g b a)`. All zero means that there is none.
fn own_color(item: Node) -> Option<Color> {
    let c = item.find("color")?;
    let v = [c.num(0)?, c.num(1)?, c.num(2)?];
    let alpha = c.num(3).unwrap_or(1.0);
    (alpha > 0.0).then(|| [v[0] as u8, v[1] as u8, v[2] as u8, (alpha.min(1.0) * 255.0) as u8])
}

/// A color of the file, changed only as much as needed to be seen on both pages.
fn readable(c: Color) -> (Color, Color) {
    let gray = 0.3 * c[0] as f64 + 0.59 * c[1] as f64 + 0.11 * c[2] as f64;
    let mix = |to: f64, amount: f64| {
        let m = |v: u8| (v as f64 * (1.0 - amount) + to * amount) as u8;
        [m(c[0]), m(c[1]), m(c[2]), c[3]]
    };
    let light = if gray > 190.0 { mix(0.0, 0.35) } else { c };
    let dark = if gray < 110.0 { mix(255.0, (110.0 - gray) / 170.0) } else { c };
    (light, dark)
}

impl<'a, 'f> Drawing<'a, 'f> {
    fn new(fonts: Fonts<'f>, images: Option<ImageSource<'a>>, lang: Lang, cancelled: &'f (dyn Fn() -> bool + Sync)) -> Self {
        let mut b = Builder::new([0.0; 2], fonts, cancelled);
        b.detail = 0.6;
        let mut level = 0;
        let mut add = |english: &str, turkish: &str, c: (Color, Color)| {
            level += 1;
            b.layer(Layer {
                name: lang.pick(english, turkish).into(),
                light: c.0,
                dark: c.1,
                visible: true,
                level,
                level_back: level,
                views: FRONT,
                listed: true,
            })
        };
        let page = add("Page and frame", "Sayfa ve çerçeve", FRAME);
        let notes = add("Text and graphics", "Yazı ve çizimler", TEXT);
        let sheets = add("Sheets", "Alt sayfalar", SHEET);
        let symbols = add("Symbols", "Semboller", OUTLINE);
        let pins = add("Pin names and numbers", "Bacak ad ve numaraları", NAME);
        let wires = add("Wires and buses", "Teller ve veri yolları", WIRE);
        let labels = add("Labels", "Etiketler", LABEL);
        let fields = add("References and values", "Referans ve değerler", FIELD);
        let info = Info { size: [0.0; 2], symbols: 0, wires: 0, sheets: 0, pins: 0, units: 0, unknown: 0 };
        Drawing { b, images, page, symbols, pins, fields, wires, labels, sheets, notes, colors: HashMap::new(), info }
    }

    /// A batch in these colors, or in that which the file wants.
    fn batch(&mut self, layer: usize, level: i32, colors: (Color, Color), own: Option<Color>) -> usize {
        let Some(own) = own else { return self.b.batch(layer, level * 4096, Some(colors)) };
        // A place of its own for each color. Few files have more than some.
        let next = 1 + self.colors.len() as i32 % 4095;
        let key = *self.colors.entry(own).or_insert(next);
        self.b.batch(layer, level * 4096 + key, Some(readable(own)))
    }

    /// A shape on the page or in a symbol. False if it is something else.
    fn shape(&mut self, item: Node, map: &dyn Fn(Point) -> Point, layer: usize, colors: (Color, Color)) -> bool {
        let kind = item.tag();
        let line: Vec<Point> = match kind {
            b"polyline" => points(item),
            b"bezier" => match points(item).as_slice() {
                &[a, b, c, d, ..] => bezier([a, b, c, d]),
                _ => return true,
            },
            b"rectangle" => match (item.point("start"), item.point("end")) {
                (Some(a), Some(c)) => {
                    vec![a, [c[0], a[1]], c, [a[0], c[1]], a]
                }
                _ => return true,
            },
            b"circle" => match (item.point("center"), item.num_of("radius")) {
                (Some(c), Some(r)) => {
                    arc_points(c, r.abs(), 0.0, std::f64::consts::TAU)
                }
                _ => return true,
            },
            b"arc" => match (item.point("start"), item.point("mid"), item.point("end")) {
                (Some(a), Some(m), Some(b)) => arc_through(a, m, b),
                (Some(a), None, Some(b)) => vec![a, b],
                _ => return true,
            },
            _ => return false,
        };
        let line: Vec<Point> = line.into_iter().map(map).collect();
        if line.is_empty() || !self.b.go(line.len()) {
            return true;
        }
        let (width, style) = stroke(item);
        let own = item.find("stroke").and_then(own_color);
        let fill = filled(item);
        if fill != Filled::No && line.len() > 2 {
            let batch = match fill {
                Filled::Body => self.batch(layer, 0, BODY, None),
                Filled::Own(c) => self.batch(layer, 0, BODY, Some(c)),
                _ => self.batch(layer, 1, colors, own),
            };
            self.b.area(batch, std::slice::from_ref(&line), Rule::NonZero);
        }
        // A negative width means that there is no line.
        if width >= 0.0 && (kind != b"polyline" || line.len() > 1) {
            let batch = self.batch(layer, 1, colors, own);
            let width = if width == 0.0 { THIN } else { width };
            self.b.styled(batch, &line, width, style);
        }

        true
    }

    fn text(&mut self, batch: usize, content: &str, at: Point, style: &Style) {
        text::draw(&mut self.b, batch, content, at, style);
    }

    /// Draws a unit of a library symbol.
    fn symbol(&mut self, symbol: &Symbol, unit: u32, style: u32, to: &Placement, others: &HashMap<String, String>) {
        let numbers = !symbol.node.find("pin_numbers").is_some_and(|n| n.on("hide"));
        let names = symbol.node.find("pin_names");
        let offset = names.and_then(|n| n.num_of("offset")).unwrap_or(0.508).clamp(0.0, 50.0);
        let names = !names.is_some_and(|n| n.on("hide"));
        let map = |p: Point| to.apply(p);
        for part in symbol.parts(unit, style) {
            for item in part.lists() {
                if !self.b.go(10) {
                    return;
                }
                match item.tag() {
                    b"pin" => self.pin(item, to, numbers, names.then_some(offset), others),
                    b"text" => {
                        let (mut s, hidden) = text_style(item);
                        let Some((at, angle)) = place(item).filter(|_| !hidden) else { continue };
                        // In tenths of a degree, unlike all others.
                        let turned = ((angle / 900.0).round() as i64 & 1 == 1) != (to.x[0] == 0.0);
                        s.angle = if turned { 90.0 } else { 0.0 };
                        s.mirror = false;
                        let batch = self.batch(self.symbols, 1, OUTLINE, None);
                        self.text(batch, &word(item, 0), to.apply(at), &s);
                    }
                    b"symbol" | b"property" => {}
                    _ => {
                        self.shape(item, &map, self.symbols, OUTLINE);
                    }
                }
            }
        }
    }

    fn pin(&mut self, item: Node, to: &Placement, numbers: bool, names: Option<f64>, others: &HashMap<String, String>) {
        let Some((at, angle)) = place(item) else { return };
        if item.on("hide") {
            return;
        }
        self.info.pins += 1;
        let length = item.num_of("length").unwrap_or(2.54).clamp(0.0, 1000.0);
        let (s, c) = angle.to_radians().sin_cos();
        let d = to.direction([c.round(), s.round()]);
        let start = to.apply(at);
        let along = |l: f64, side: f64| [start[0] + d[0] * l - d[1] * side, start[1] + d[1] * l + d[0] * side];
        let batch = self.batch(self.symbols, 2, PIN, None);
        let kind = item.arg_text(1);
        let inverted = kind.contains("inverted");
        const R: f64 = 0.6;
        let end = if inverted { (length - 2.0 * R).max(0.0) } else { length };
        self.b.line(batch, start, along(end, 0.0), THIN);
        if inverted {
            self.b.circle(batch, along(length - R, 0.0), R, THIN);
        }
        if kind.contains("clock") {
            self.b.polyline(batch, &[along(length, -R), along(length + 1.5 * R, 0.0), along(length, R)], THIN);
        }
        // The upper side of the pin, as the text on it is read.
        let up = if d[0] > 0.5 || d[1] < -0.5 { -1.0 } else { 1.0 };
        if kind.contains("low") && !kind.starts_with("output") {
            self.b.polyline(batch, &[along(length - 2.0 * R, 0.0), along(length - 2.0 * R, up * R * 1.6), along(length, 0.0)], THIN);
        }
        if kind.starts_with("output_low") {
            self.b.line(batch, along(length - 2.0 * R, 0.0), along(length, up * R * 1.6), THIN);
        }
        if kind == "non_logic" {
            for s in [-R, R] {
                self.b.line(batch, along(length - R, -s), along(length + R, s), THIN);
            }
        }
        let level = d[0].abs() > 0.5;
        let turn = if level { 0.0 } else { 90.0 };
        // Does the direction of the pin agree with that of reading?
        let forward = if level { d[0] > 0.0 } else { d[1] < 0.0 };
        let mut above = 0.0;
        if let (Some(n), true) = (item.find("number"), numbers) {
            let (mut s, hidden) = text_style(n);
            let content = n.arg_text(0);
            if !hidden && !content.is_empty() && content != "~" {
                (s.h, s.v, s.angle) = (0, 1, turn);
                let batch = self.batch(self.pins, 0, NUMBER, None);
                self.text(batch, &content, along(length / 2.0, up * (0.2 + s.pen())), &s);
                above = 1.0;
            }
        }
        if let (Some(n), Some(offset)) = (item.find("name"), names) {
            let (mut s, hidden) = text_style(n);
            // A symbol can use a pin for something else, which has a name of its own.
            let chosen = item.find("number").filter(|_| !others.is_empty()).and_then(|n| others.get(&*n.arg_text(0)));
            let content = chosen.map_or_else(|| n.arg_text(0), |c| c.as_str().into());
            if !hidden && !content.is_empty() && content != "~" {
                s.angle = turn;
                let batch = self.batch(self.pins, 1, NAME, None);
                if offset > 0.0 {
                    (s.h, s.v) = (if forward { -1 } else { 1 }, 0);
                    self.text(batch, &content, along(length + offset, 0.0), &s);
                } else {
                    // Above the pin, and the number then has to share the place.
                    (s.h, s.v) = (0, if above > 0.0 { -1 } else { 1 });
                    let side = if above > 0.0 { -up } else { up };
                    self.text(batch, &content, along(length / 2.0, side * (0.2 + s.pen())), &s);
                }
            }
        }
    }

    /// Reference, value and other visible fields of a placed symbol. Their
    /// positions are on the page, but their direction turns with the symbol.
    fn field(&mut self, item: Node, content: &str, to: Option<&Placement>, layer: usize, colors: (Color, Color)) {
        let (mut style, hidden) = text_style(item);
        if hidden || content.is_empty() || content == "~" {
            return;
        }
        let Some((at, angle)) = place(item) else { return };
        let content = if item.on("show_name") { format!("{}: {content}", word(item, 0)) } else { content.to_string() };
        let vertical = (angle / 90.0).round() as i64 & 1 == 1;
        let own = item.find("effects").and_then(|e| e.find("font")).and_then(own_color);
        let batch = self.batch(layer, 3, colors, own);
        let Some(to) = to else {
            style.angle = if vertical { 90.0 } else { 0.0 };
            return self.text(batch, &content, at, &style);
        };
        // Where the middle of the text is, in the symbol and then on the page.
        let [w, h] = text::measure(&mut self.b.fonts, &content, &style);
        let w = w - 0.2 * style.width;
        let middle = [-(style.h as f64) * w / 2.0, style.v as f64 * h / 2.0]; // y up
        let middle = if vertical { [-middle[1], middle[0]] } else { middle };
        let d = to.direction(middle);
        let turned = to.x[0] == 0.0;
        style.angle = if vertical != turned { 90.0 } else { 0.0 };
        (style.h, style.v, style.mirror) = (0, 0, false);
        self.text(batch, &content, [at[0] + d[0], at[1] + d[1]], &style);
    }

    fn placed(&mut self, item: Node, library: &HashMap<String, Symbol>) {
        let Some((at, angle)) = place(item) else { return };
        self.info.symbols += 1;
        let mirror = item.value("mirror").unwrap_or_default();
        let to = Placement::new(at, angle, &mirror);
        let name = item.value("lib_name").or(item.value("lib_id")).unwrap_or_default();
        let unit = item.num_of("unit").unwrap_or(1.0).max(1.0) as u32;
        let style = item.num_of("body_style").or(item.num_of("convert")).unwrap_or(1.0).max(1.0) as u32;
        let mut several = false;
        let others: HashMap<String, String> =
            item.all("pin").filter_map(|p| Some((p.arg_text(0).into_owned(), p.value("alternate")?.into_owned()))).collect();
        let before = std::mem::replace(&mut self.b.bounds, Rect::EMPTY);
        match library.get(&*name) {
            Some(s) => {
                several = s.units > 1;
                self.symbol(s, unit, style, &to, &others);
            }
            None => self.info.unknown += 1,
        }
        if item.on("dnp") && !self.b.bounds.is_empty() {
            // Not to be fitted: crossed out. The position can be at its edge.
            let batch = self.batch(self.symbols, 4, two(0xd03030, 0xff6a60), None);
            let Rect { min, max } = self.b.bounds;
            self.b.line(batch, min, max, 0.3);
            self.b.line(batch, [min[0], max[1]], [max[0], min[1]], 0.3);
        }
        self.b.bounds.join(&before);
        let values: HashMap<String, String> =
            item.all("property").map(|p| (word(p, 0).to_uppercase(), word(p, 1).into_owned())).collect();
        for p in item.all("property") {
            if !self.b.go(10) {
                return;
            }
            let mut content = word(p, 1).into_owned();
            if several && word(p, 0) == "Reference" {
                content.push_str(&letters(unit));
            }
            let content = expand(&content, &|name| values.get(&name.to_uppercase()).cloned());
            self.field(p, &content, Some(&to), self.fields, FIELD);
        }
    }

    fn label(&mut self, item: Node, kind: &[u8]) {
        let (mut style, hidden) = text_style(item);
        let Some((at, angle)) = place(item).filter(|_| !hidden) else { return };
        let quarter = (angle / 90.0).round().rem_euclid(4.0) as usize;
        // Where the text goes from its position: right, up, left, down.
        let d = [[1.0, 0.0], [0.0, -1.0], [-1.0, 0.0], [0.0, 1.0]][quarter];
        self.label_at(item, &item.arg_text(0), at, d, kind, &mut style);
    }

    fn label_at(&mut self, item: Node, content: &str, at: Point, d: Point, kind: &[u8], style: &mut Style) {
        let along = |l: f64, side: f64| [at[0] + d[0] * l - d[1] * side, at[1] + d[1] * l + d[0] * side];
        style.angle = if d[0] != 0.0 { 0.0 } else { 90.0 };
        style.h = if d[0] > 0.0 || d[1] < 0.0 { -1 } else { 1 };
        style.mirror = false;
        let own = item.find("effects").and_then(|e| e.find("font")).and_then(own_color);
        let h = style.height;
        let up = if d[0] > 0.0 || d[1] < 0.0 { -1.0 } else { 1.0 };
        if kind == b"label" {
            style.v = 1;
            let batch = self.batch(self.labels, 1, LABEL, own);
            return self.text(batch, content, along(0.0, up * (0.2 * h + style.pen())), style);
        }
        let global = kind == b"global_label";
        let colors = match kind {
            b"global_label" => GLOBAL,
            b"pin" => SHEET,
            _ => HIERARCHICAL,
        };
        style.v = 0;
        let layer = if kind == b"pin" { self.sheets } else { self.labels };
        let batch = self.batch(layer, 3, colors, own);
        let shape = item.value("shape").unwrap_or_else(|| item.arg_text(1));
        let (into, out) = (matches!(&*shape, "input" | "bidirectional" | "tri_state"), matches!(&*shape, "output" | "bidirectional" | "tri_state"));
        if global {
            let width = text::measure(&mut self.b.fonts, content, style)[0] - 0.2 * style.width;
            let r = h * 0.85;
            let start = if into { r } else { 0.0 };
            let text = start + 0.35 * h;
            let end = text + width + 0.35 * h;
            let mut line = vec![along(start, -r), along(end, -r)];
            if out {
                line.push(along(end + r, 0.0));
            }
            line.extend([along(end, r), along(start, r)]);
            if into {
                line.push(along(0.0, 0.0));
            }
            line.push(line[0]);
            self.b.polyline(batch, &line, THIN);
            self.text(batch, content, along(text, 0.0), style);
        } else {
            let r = h * 0.42;
            // On a sheet, the signal goes in where it comes out of a label.
            let (near, far) = if kind == b"pin" { (out, into) } else { (into, out) };
            let end = 2.2 * r;
            let mut line = vec![along(if near { r } else { 0.0 }, -r), along(if far { end - r } else { end }, -r)];
            if far {
                line.push(along(end, 0.0));
            }
            line.extend([along(if far { end - r } else { end }, r), along(if near { r } else { 0.0 }, r)]);
            if near {
                line.push(along(0.0, 0.0));
            }
            line.push(line[0]);
            self.b.polyline(batch, &line, THIN);
            self.text(batch, content, along(end + 0.35 * h, 0.0), style);
        }
    }

    fn sheet(&mut self, item: Node) {
        let (Some((at, _)), Some([w, h])) = (place(item), item.point("size")) else { return };
        self.info.sheets += 1;
        let c = [[at[0], at[1]], [at[0] + w, at[1]], [at[0] + w, at[1] + h], [at[0], at[1] + h]];
        let fill = item.find("fill").and_then(own_color);
        let batch = self.batch(self.sheets, 0, SHEET_FILL, fill);
        self.b.quad(batch, c);
        let (width, style) = stroke(item);
        let batch = self.batch(self.sheets, 1, SHEET, item.find("stroke").and_then(own_color));
        self.b.styled(batch, &[c[0], c[1], c[2], c[3], c[0]], if width > 0.0 { width } else { THIN }, style);
        for p in item.all("property") {
            let content = word(p, 1);
            let file = matches!(&*word(p, 0), "Sheetfile" | "Sheet file");
            let content = if file { format!("File: {content}") } else { content.into_owned() };
            self.field(p, &content, None, self.sheets, if file { HIERARCHICAL } else { SHEET });
        }
        for pin in item.all("pin") {
            let (mut s, hidden) = text_style(pin);
            let Some((at, angle)) = place(pin).filter(|_| !hidden) else { continue };
            // The text is inside of the sheet, away from the edge.
            let quarter = (angle / 90.0).round().rem_euclid(4.0) as usize;
            let d = [[-1.0, 0.0], [0.0, 1.0], [1.0, 0.0], [0.0, -1.0]][quarter];
            self.label_at(pin, &pin.arg_text(0), at, d, b"pin", &mut s);
        }
    }

    fn text_box(&mut self, item: Node, lines: bool) {
        let Some((at, angle)) = place(item) else { return };
        let Some([w, h]) = item.point("size") else { return };
        let (mut style, _) = text_style(item);
        let c = [[at[0], at[1]], [at[0] + w, at[1]], [at[0] + w, at[1] + h], [at[0], at[1] + h], [at[0], at[1]]];
        if let Filled::Own(color) = filled(item) {
            let batch = self.batch(self.notes, 0, BODY, Some(color));
            self.b.quad(batch, [c[0], c[1], c[2], c[3]]);
        }
        let (width, line) = stroke(item);
        if lines && width >= 0.0 {
            let batch = self.batch(self.notes, 1, TEXT, item.find("stroke").and_then(own_color));
            self.b.styled(batch, &c, if width > 0.0 { width } else { THIN }, line);
        }
        let margin = item.num_of("margins").unwrap_or(style.height * 0.75).clamp(0.0, 0.4 * w.abs().min(h.abs()));
        let vertical = (angle / 90.0).round() as i64 & 1 == 1;
        let (along, across) = if vertical { (h.abs(), w.abs()) } else { (w.abs(), h.abs()) };
        let content = text::wrap(&mut self.b.fonts, &item.arg_text(0), &style, along - 2.0 * margin);
        let (x, y) = (style.h as f64 * (along / 2.0 - margin), style.v as f64 * (across / 2.0 - margin));
        let center = [at[0] + w / 2.0, at[1] + h / 2.0];
        let p = if vertical { [center[0] + y, center[1] - x] } else { [center[0] + x, center[1] + y] };
        style.angle = if vertical { 90.0 } else { 0.0 };
        let own = item.find("effects").and_then(|e| e.find("font")).and_then(own_color);
        let batch = self.batch(self.notes, 2, TEXT, own);
        self.text(batch, &content, p, &style);
    }

    fn item(&mut self, item: Node, library: &HashMap<String, Symbol>) {
        let same = |p: Point| p;
        match item.tag() {
            kind @ (b"wire" | b"bus") => {
                self.info.wires += 1;
                let (width, style) = stroke(item);
                let bus = kind == b"bus";
                let own = item.find("stroke").and_then(own_color);
                let batch = self.batch(self.wires, 0, if bus { BUS } else { WIRE }, own);
                let batch = if bus && own.is_none() { self.batch(self.wires, 1, BUS, None) } else { batch };
                let width = if width > 0.0 { width } else if bus { BUS_WIDTH } else { THIN };
                self.b.styled(batch, &points(item), width, style);
            }
            b"bus_entry" => {
                if let (Some((at, _)), Some(size)) = (place(item), item.point("size")) {
                    let batch = self.batch(self.wires, 0, WIRE, None);
                    self.b.line(batch, at, [at[0] + size[0], at[1] + size[1]], THIN);
                }
            }
            b"junction" => {
                if let Some((at, _)) = place(item) {
                    let d = item.num_of("diameter").filter(|&d| d > 0.0).unwrap_or(0.9);
                    let batch = self.batch(self.wires, 2, WIRE, own_color(item));
                    self.b.disc(batch, at, d / 2.0);
                }
            }
            b"no_connect" => {
                if let Some((at, _)) = place(item) {
                    let batch = self.batch(self.wires, 3, CROSS, None);
                    const R: f64 = 0.61;
                    self.b.line(batch, [at[0] - R, at[1] - R], [at[0] + R, at[1] + R], THIN);
                    self.b.line(batch, [at[0] - R, at[1] + R], [at[0] + R, at[1] - R], THIN);
                }
            }
            b"symbol" => self.placed(item, library),
            kind @ (b"label" | b"global_label" | b"hierarchical_label") => self.label(item, kind),
            b"netclass_flag" | b"directive_label" => {
                if let Some((at, angle)) = place(item) {
                    let l = item.num_of("length").unwrap_or(2.54);
                    let (s, c) = angle.to_radians().sin_cos();
                    let end = [at[0] - l * s, at[1] - l * c];
                    let batch = self.batch(self.labels, 0, LABEL, None);
                    self.b.line(batch, at, end, THIN);
                    self.b.circle(batch, [end[0] - 0.5 * s, end[1] - 0.5 * c], 0.5, THIN);
                }
            }
            b"text" => {
                let (mut style, hidden) = text_style(item);
                let Some((at, angle)) = place(item).filter(|_| !hidden) else { return };
                style.angle = if (angle / 90.0).round() as i64 & 1 == 1 { 90.0 } else { 0.0 };
                let own = item.find("effects").and_then(|e| e.find("font")).and_then(own_color);
                let batch = self.batch(self.notes, 2, TEXT, own);
                self.text(batch, &item.arg_text(0), at, &style);
            }
            b"text_box" => self.text_box(item, true),
            b"table" => {
                for cell in item.find("cells").into_iter().flat_map(|c| c.lists()) {
                    if !self.b.go(10) {
                        return;
                    }
                    if in_other_cell(cell) {
                        continue;
                    }
                    self.text_box(cell, true);
                }
            }
            b"rule_area" => {
                for p in item.lists() {
                    self.shape(p, &same, self.notes, TEXT);
                }
            }
            b"sheet" => self.sheet(item),
            b"image" => {
                if !picture(&mut self.b, self.notes, item, self.images) {
                    self.info.unknown += 1;
                }
            }
            _ => {
                self.shape(item, &same, self.notes, TEXT);
            }
        }
    }

    fn page(&mut self, root: Node, file: &str, lang: Lang) -> [f64; 2] {
        let paper = root.find("paper").or(root.find("page"));
        let name = paper.map_or("A4".into(), |p| p.arg_text(0));
        let known: &[(&str, [f64; 2])] = &[
            ("A5", [210.0, 148.0]), ("A4", [297.0, 210.0]), ("A3", [420.0, 297.0]), ("A2", [594.0, 420.0]), ("A1", [841.0, 594.0]),
            ("A0", [1189.0, 841.0]), ("A", [279.4, 215.9]), ("B", [431.8, 279.4]), ("C", [558.8, 431.8]), ("D", [863.6, 558.8]),
            ("E", [1117.6, 863.6]), ("USLetter", [279.4, 215.9]), ("USLegal", [355.6, 215.9]), ("USLedger", [431.8, 279.4]),
        ];
        let mut size = known.iter().find(|k| k.0 == name).map_or([297.0, 210.0], |k| k.1);
        if let (Some(p), "User") = (paper, &*name) {
            size = [p.num(1).unwrap_or(297.0).clamp(10.0, 20000.0), p.num(2).unwrap_or(210.0).clamp(10.0, 20000.0)];
        }
        if paper.is_some_and(|p| p.has("portrait")) {
            size.swap(0, 1);
        }
        let [w, h] = size;
        let batch = self.b.batch(self.page, -10, Some(PAGE));
        self.b.quad(batch, [[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]]);
        let batch = self.b.batch(self.page, 0, None);
        let frame = |b: &mut Builder, inset: f64| {
            let (x, y) = (w - inset, h - inset);
            b.polyline(batch, &[[inset, inset], [x, inset], [x, y], [inset, y], [inset, inset]], THIN);
        };
        frame(&mut self.b, 8.0);
        frame(&mut self.b, 12.0);
        // Marks around the page, about every 50 mm.
        let mark = Style { height: 1.8, width: 1.8, ..Style::default() };
        for (k, length) in [w, h].into_iter().enumerate() {
            let n = ((length - 24.0) / 50.0).round().clamp(1.0, 100.0);
            let step = (length - 24.0) / n;
            for i in 0..n as u32 {
                let p = 12.0 + step * i as f64;
                let name = if k == 0 { (i + 1).to_string() } else { letters(i + 1) };
                for inner in [8.0, if k == 0 { h } else { w } - 12.0] {
                    let at = |along: f64, across: f64| if k == 0 { [along, across] } else { [across, along] };
                    if i > 0 {
                        self.b.line(batch, at(p, inner), at(p, inner + 4.0), THIN);
                    }
                    text::draw(&mut self.b, batch, &name, at(p + step / 2.0, inner + 2.0), &mark);
                }
            }
        }
        // The title.
        let block = root.find("title_block");
        let get = |tag: &str| block.and_then(|b| b.value(tag)).unwrap_or_default().into_owned();
        let (left, right, bottom) = ((w - 12.0 - 110.0).max(12.0), w - 12.0, h - 12.0);
        let comments: Vec<String> = block
            .into_iter()
            .flat_map(|b| b.all("comment"))
            .map(|c| c.arg_text(1).into_owned())
            .filter(|c| !c.is_empty())
            .take(9)
            .collect();
        let top = bottom - 22.0 - 4.0 * comments.len() as f64;
        self.b.polyline(batch, &[[left, bottom], [left, top], [right, top]], THIN);
        for y in [bottom - 6.0, bottom - 16.0, bottom - 22.0] {
            self.b.line(batch, [left, y], [right, y], THIN);
        }
        let plain = Style { h: -1, height: 1.6, width: 1.6, ..Style::default() };
        let strong = Style { height: 3.0, width: 3.0, bold: true, ..plain.clone() };
        let ink = self.b.batch(self.page, 1, Some(two(0x4c555f, 0xb4bdc7)));
        let mut write = |content: String, x: f64, y: f64, room: f64, style: &Style| {
            let wide = text::measure(&mut self.b.fonts, &content, style)[0];
            let k = (room / wide.max(0.1)).min(1.0);
            let s = Style { height: style.height * k.max(0.5), width: style.width * k, ..style.clone() };
            text::draw(&mut self.b, ink, &content, [x, y], &s);
        };
        write(get("title"), left + 2.0, bottom - 11.0, right - left - 4.0, &strong);
        write(get("company"), left + 2.0, bottom - 19.0, right - left - 4.0, &plain);
        let field = |name: &str, v: String| if v.is_empty() { v } else { format!("{name}: {v}") };
        let half = (right - left) / 2.0;
        write(field(lang.pick("Date", "Tarih"), get("date")), left + 2.0, bottom - 3.0, 38.0, &plain);
        write(field(lang.pick("Rev", "Rev"), get("rev")), left + 42.0, bottom - 3.0, 20.0, &plain);
        write(format!("{name}  {file}"), left + half + 9.0, bottom - 3.0, half - 11.0, &plain);
        for (i, c) in comments.into_iter().enumerate() {
            write(c, left + 2.0, bottom - 24.0 - 4.0 * i as f64, right - left - 4.0, &plain);
        }
        size
    }
}

/// 1 is A, 26 is Z, 27 is AA.
fn letters(mut n: u32) -> String {
    let mut out = Vec::new();
    while n > 0 {
        out.push(b'A' + ((n - 1) % 26) as u8);
        n = (n - 1) / 26;
    }
    out.reverse();
    String::from_utf8(out).unwrap()
}

/// A symbol of a library, or of the copy of it that is in a schematic.
#[derive(Clone)]
pub struct Symbol<'t> {
    pub name: String,
    /// Has the drawing. For a derived symbol this is that of the parent.
    node: Node<'t>,
    /// Has the fields.
    own: Node<'t>,
    /// The parts of the drawing, with their unit and style.
    parts: Rc<Vec<(u32, u32, Node<'t>)>>,
    pub units: u32,
}

impl<'t> Symbol<'t> {
    /// The unit and the style in a name such as `LM358_2_1`.
    fn unit_of(part: Node) -> Option<(u32, u32)> {
        let name = part.arg_text(0);
        let mut words = name.rsplitn(3, '_');
        let style = words.next()?.parse().ok()?;
        Some((words.next()?.parse().ok()?, style))
    }
    fn parts(&self, unit: u32, style: u32) -> Vec<Node<'t>> {
        let fits = |p: &&(u32, u32, Node)| (p.0 == 0 || p.0 == unit) && (p.1 == 0 || p.1 == style);
        let mut parts: Vec<Node> = self.parts.iter().filter(fits).map(|p| p.2).collect();
        parts.push(self.node);
        parts
    }
    /// For the list. `known`: those of the parents, by their place in the file.
    pub fn description(&self, known: &mut HashMap<u32, String>) -> String {
        let get = |n: Node| ["Description", "ki_description"].map(|name| field(n, name).filter(|v| !v.is_empty() && v != "~"));
        let short = |v: Option<String>| v.unwrap_or_default().chars().take(MAX_DESCRIPTION).collect::<String>();
        let [new, old] = get(self.own);
        if new.is_some() || self.own.index() == self.node.index() {
            return short(new.or(old));
        }
        let parent = known.entry(self.node.index()).or_insert_with(|| {
            let [new, old] = get(self.node);
            short(new.or(old))
        });
        old.map_or_else(|| parent.clone(), |old| short(Some(old)))
    }
}

/// In characters. Many symbols can have the same one from their parent.
const MAX_DESCRIPTION: usize = 500;

fn field(symbol: Node, name: &str) -> Option<String> {
    symbol.all("property").find(|p| word(*p, 0) == name).map(|p| word(p, 1).into_owned())
}

/// Unit, body style and drawing of each part.
type Parts<'t> = Rc<Vec<(u32, u32, Node<'t>)>>;

/// All symbols in a list, in the order of the file.
pub fn symbols<'t>(list: Node<'t>) -> Vec<Symbol<'t>> {
    let all: HashMap<String, Node<'t>> = list.all("symbol").map(|s| (s.arg_text(0).into_owned(), s)).collect();
    // Many symbols can be derived from the same one.
    let mut known: HashMap<u32, Parts<'t>> = HashMap::new();
    let mut parents: HashMap<u32, Option<Node<'t>>> = HashMap::new();
    list.all("symbol")
        .map(|own| {
            let mut node = own;
            for _ in 0..16 {
                // The parent can have the name of the library in front.
                let find = || node.value("extends").and_then(|name| all.get(&*name).copied());
                let Some(next) = *parents.entry(node.index()).or_insert_with(find) else { break };
                node = next;
            }
            let read = || node.all("symbol").filter_map(|p| Symbol::unit_of(p).map(|(u, s)| (u, s, p))).collect::<Vec<_>>().into();
            let parts = known.entry(node.index()).or_insert_with(read).clone();
            let units = parts.iter().map(|p| p.0).max().unwrap_or(1).clamp(1, 500);
            Symbol { name: own.arg_text(0).into_owned(), node, own, parts, units }
        })
        .collect()
}

pub fn read<'a, 'f>(
    root: Node,
    file: &str,
    fonts: Fonts<'f>,
    images: Option<ImageSource<'a>>,
    lang: Lang,
    cancelled: &'f (dyn Fn() -> bool + Sync),
) -> Result<(Scene, Info), Error> {
    let mut d = Drawing::new(fonts, images, lang, cancelled);
    let library: HashMap<String, Symbol> =
        root.find("lib_symbols").map(symbols).unwrap_or_default().into_iter().map(|s| (s.name.clone(), s)).collect();
    let size = d.page(root, file, lang);
    let page = Rect { min: [0.0; 2], max: size };
    d.b.bounds = Rect::EMPTY;
    for item in root.lists() {
        if !d.b.go(10) {
            break;
        }
        if !matches!(item.tag(), b"lib_symbols" | b"title_block" | b"paper" | b"page" | b"symbol_instances" | b"sheet_instances") {
            d.item(item, &library);
        }
    }
    d.b.check()?;
    // What was put beside the page is shown too. But if it is far away, the page
    // would get too small, and one has to zoom out to see it.
    let mut bounds = page;
    bounds.join(&d.b.bounds);
    if bounds.size()[0] > 1.8 * size[0] || bounds.size()[1] > 1.8 * size[1] {
        bounds = page;
    }
    d.info.size = size;
    Ok((d.b.finish(AROUND, bounds, false)?, d.info))
}

/// One symbol of a library, with all of its units side by side.
pub fn read_symbol<'f>(
    tree: &Tree,
    index: usize,
    fonts: Fonts<'f>,
    lang: Lang,
    cancelled: &'f (dyn Fn() -> bool + Sync),
) -> Result<(Scene, Info), Error> {
    let all = symbols(tree.root());
    let symbol = all.get(index).ok_or(Error::Nothing)?;
    let mut d = Drawing::new(fonts, None, lang, cancelled);
    let none = HashMap::new();
    let mut x = 0.0;
    let mut all_bounds = Rect::EMPTY;
    for unit in 1..=symbol.units {
        // First to see how large it is, then at its place.
        d.b.bounds = Rect::EMPTY;
        let mut probe = Drawing::new(Fonts::new(d.b.fonts.system), None, lang, cancelled);
        let zero = Placement::new([0.0; 2], 0.0, "");
        d.b.go(symbol.parts.len());
        probe.symbol(symbol, unit, 1, &zero, &none);
        d.b.check()?;
        probe.b.check()?;
        let size = probe.b.bounds;
        if size.is_empty() {
            if symbol.units == 1 {
                break;
            }
            continue;
        }
        let shift = if unit == 1 { 0.0 } else { x - size.min[0] };
        let to = Placement::new([shift, 0.0], 0.0, "");
        d.symbol(symbol, unit, 1, &to, &none);
        if symbol.units > 1 {
            let style = Style { v: -1, height: 1.8, width: 1.8, ..Style::default() };
            let batch = d.batch(d.notes, 2, TEXT, None);
            let name = format!("{} {}", lang.pick("Unit", "Birim"), letters(unit));
            d.text(batch, &name, [shift + (size.min[0] + size.max[0]) / 2.0, size.max[1] + 2.0], &style);
        }
        if unit == 1 {
            // The fields are at their places around the first unit.
            let own: HashSet<String> = symbol.own.all("property").map(|p| word(p, 0).into_owned()).collect();
            let derived = symbol.node.index() != symbol.own.index();
            let more = symbol.node.all("property").filter(|p| derived && !own.contains(&*word(*p, 0)));
            for p in symbol.own.all("property").chain(more) {
                let content = word(p, 1).into_owned();
                let (style, hidden) = text_style(p);
                let Some((at, angle)) = place(p).filter(|_| !hidden && !content.is_empty()) else { continue };
                let turned = (angle / 90.0).round() as i64 & 1 == 1 || (angle / 900.0).round() as i64 & 1 == 1;
                let style = Style { angle: if turned { 90.0 } else { 0.0 }, ..style };
                let batch = d.batch(d.fields, 3, FIELD, None);
                d.text(batch, &content, to.apply(at), &style);
            }
        }
        all_bounds.join(&d.b.bounds);
        x = d.b.bounds.max[0].max(x) + 6.0;
    }
    if all_bounds.is_empty() {
        return Err(Error::Nothing);
    }
    // Small symbols are not blown up to the whole window.
    let c = all_bounds.center();
    let half = [0, 1].map(|k| (all_bounds.size()[k] / 2.0 + 1.5).max(8.0));
    d.info.units = symbol.units as usize;
    d.info.size = all_bounds.size();
    let bounds = Rect { min: [c[0] - half[0], c[1] - half[1]], max: [c[0] + half[0], c[1] + half[1]] };
    Ok((d.b.finish(PAGE, bounds, false)?, d.info))
}

