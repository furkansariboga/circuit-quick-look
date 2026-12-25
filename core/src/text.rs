//! Lays out and draws text: alignment, rotation, mirroring, several lines, and
//! the marks for overbars, superscripts and subscripts.
use crate::fill::Rule;
use crate::font;
use crate::scene::Builder;
use std::collections::HashMap;

pub const BOLD: u32 = 1;
pub const ITALIC: u32 = 2;
pub const SERIF: u32 = 4;
pub const MONO: u32 = 8;

/// The outline of a character from a font of the system. A capital letter is 1
/// high and y points up.
#[derive(Clone, Default)]
pub struct Outline {
    pub contours: Vec<Vec<[f64; 2]>>,
    pub advance: f64,
}

pub type GlyphSource<'f> = &'f dyn Fn(char, u32) -> Option<Outline>;

#[derive(Default)]
pub struct Fonts<'f> {
    pub system: Option<GlyphSource<'f>>,
    known: HashMap<(char, u32), Option<std::rc::Rc<Outline>>>,
    lines: HashMap<char, Option<std::rc::Rc<font::Glyph>>>,
}

impl<'f> Fonts<'f> {
    pub fn new(system: Option<GlyphSource<'f>>) -> Self {
        Fonts { system, ..Default::default() }
    }
    fn outline(&mut self, c: char, style: u32) -> Option<std::rc::Rc<Outline>> {
        let source = self.system?;
        self.known.entry((c, style)).or_insert_with(|| source(c, style).map(Into::into)).clone()
    }
    fn stroke(&mut self, c: char) -> Option<std::rc::Rc<font::Glyph>> {
        self.lines.entry(c).or_insert_with(|| font::glyph(c).map(Into::into)).clone()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    pub height: f64,
    pub width: f64,
    pub pen: f64,
    pub bold: bool,
    pub italic: bool,
    pub mirror: bool,
    /// -1: the text starts at its position; 0: centered; 1: it ends there.
    pub h: i8,
    /// -1: the position is at the top; 0: in the middle; 1: at the bottom.
    pub v: i8,
    /// Counterclockwise, in degrees.
    pub angle: f64,
    /// Use the system's fonts, with these style bits.
    pub face: Option<u32>,
    pub spacing: f64,
}

impl Default for Style {
    fn default() -> Self {
        Style {
            height: 1.27,
            width: 1.27,
            pen: 0.0,
            bold: false,
            italic: false,
            mirror: false,
            h: 0,
            v: 0,
            angle: 0.0,
            face: None,
            spacing: 1.0,
        }
    }
}

impl Style {
    pub fn pen(&self) -> f64 {
        let small = self.height.min(self.width).abs();
        let pen = if self.pen > 0.0 { self.pen } else { small / if self.bold { 5.0 } else { 8.0 } };
        pen.min(small / 3.5)
    }
}

struct Mark {
    c: char,
    bar: bool,
    /// 1: superscript, -1: subscript
    script: i8,
}

const MAX_CHARACTERS: usize = 20_000;

/// Finds the marks `~{...}`, `^{...}` and `_{...}`, and names such as `{slash}`.
fn read(text: &str) -> Vec<Vec<Mark>> {
    let c: Vec<char> = text.chars().take(MAX_CHARACTERS).collect();
    let last = c.iter().rposition(|&c| c == '}');
    let mut lines = vec![Vec::new()];
    let mut open: Vec<(bool, i8)> = vec![(false, 0)];
    let mut i = 0;
    while i < c.len() {
        let (bar, script) = *open.last().unwrap();
        let next = c.get(i + 1).copied();
        match c[i] {
            '~' | '^' | '_' if next == Some('{') && open.len() < 16 && last > Some(i) => {
                open.push(match c[i] {
                    '~' => (true, script),
                    '^' => (bar, 1),
                    _ => (bar, -1),
                });
                i += 2;
                continue;
            }
            '}' if open.len() > 1 => {
                open.pop();
            }
            '{' => {
                let names = [
                    ("slash", '/'), ("backslash", '\\'), ("space", ' '), ("colon", ':'), ("brace", '{'), ("lt", '<'), ("gt", '>'),
                    ("dblquote", '"'), ("quote", '\''), ("bar", '|'), ("tab", '\t'), ("return", ' '),
                ];
                let end = c[i..].iter().take(12).position(|&c| c == '}').map(|n| i + n);
                let name: Option<String> = end.map(|end| c[i + 1..end].iter().collect());
                match names.iter().find(|n| Some(n.0) == name.as_deref()) {
                    Some(&(_, c)) => {
                        lines.last_mut().unwrap().push(Mark { c, bar, script });
                        i = end.unwrap();
                    }
                    None => lines.last_mut().unwrap().push(Mark { c: '{', bar, script }),
                }
            }
            '\n' => lines.push(Vec::new()),
            '\r' => {}
            c => lines.last_mut().unwrap().push(Mark { c, bar, script }),
        }
        i += 1;
    }
    if lines.len() > 1 && lines.last().unwrap().is_empty() {
        lines.pop();
    }
    lines
}

fn scale_of(script: i8) -> f64 {
    if script == 0 {
        1.0
    } else {
        0.7
    }
}

fn advance(fonts: &mut Fonts, c: char, face: Option<u32>) -> f64 {
    if face.is_none() {
        if let Some(g) = fonts.stroke(c) {
            return g.advance;
        }
    }
    let outline = fonts.outline(c, face.unwrap_or(0));
    outline.map(|o| o.advance).or_else(|| fonts.stroke(c).map(|g| g.advance)).unwrap_or(0.9)
}

fn line_width(fonts: &mut Fonts, line: &[Mark], style: &Style) -> f64 {
    line.iter().map(|m| advance(fonts, m.c, style.face) * scale_of(m.script)).sum::<f64>() * style.width
}

fn line_height(style: &Style) -> f64 {
    style.height * 1.62 * style.spacing
}

/// Width and height of the text, without rotation.
pub fn measure(fonts: &mut Fonts, text: &str, style: &Style) -> [f64; 2] {
    let lines = read(text);
    let width = lines.iter().map(|l| line_width(fonts, l, style)).fold(0.0, f64::max);
    [width, style.height + (lines.len() - 1) as f64 * line_height(style)]
}

/// Breaks lines between words, so that they fit into the width.
pub fn wrap(fonts: &mut Fonts, text: &str, style: &Style, width: f64) -> String {
    let mut out = String::new();
    for (n, line) in text.split('\n').enumerate() {
        if n > 0 {
            out.push('\n');
        }
        let mut used = 0.0;
        for word in line.split(' ') {
            if out.len() > 4 * MAX_CHARACTERS {
                return out;
            }
            let own = measure(fonts, word, style)[0];
            let space = advance(fonts, ' ', style.face) * style.width;
            if used > 0.0 && used + space + own > width {
                out.push('\n');
                used = 0.0;
            } else if used > 0.0 {
                out.push(' ');
                used += space;
            }
            out.push_str(word);
            used += own.max(1e-9);
        }
    }
    out
}

/// The corners of a box around the text, with some space, if it is drawn at `at`.
pub fn frame(fonts: &mut Fonts, text: &str, at: [f64; 2], style: &Style) -> [[f64; 2]; 4] {
    let [w, h] = measure(fonts, text, style);
    let (w, space) = (w - 0.2 * style.width, 0.35 * style.height);
    let start = |side: i8, size: f64| -(side as f64 + 1.0) / 2.0 * size;
    let (x, y) = (start(style.h, w), start(style.v, h));
    let (sin, cos) = style.angle.to_radians().sin_cos();
    [[x - space, y - space], [x + w + space, y - space], [x + w + space, y + h + space], [x - space, y + h + space]].map(|p| {
        let x = if style.mirror { -p[0] } else { p[0] };
        [at[0] + x * cos + p[1] * sin, at[1] - x * sin + p[1] * cos]
    })
}

pub fn draw(b: &mut Builder, batch: usize, text: &str, at: [f64; 2], style: &Style) {
    if style.height.abs() < 1e-4 || style.width.abs() < 1e-4 || text.is_empty() {
        return;
    }
    if !b.go(text.len().min(MAX_CHARACTERS)) {
        return;
    }
    let lines = read(text);
    let pen = style.pen();
    let step = line_height(style);
    let block = style.height + (lines.len() - 1) as f64 * step;
    // The base line of the first line, from the position; y pointing down.
    let first = style.height
        + match style.v {
            -1 => 0.0,
            0 => -block / 2.0,
            _ => -block,
        };
    let (sin, cos) = style.angle.to_radians().sin_cos();
    let flip = if style.mirror { -1.0 } else { 1.0 };
    let detail = if b.detail > 0.0 { style.height * b.detail as f64 } else { 0.0 };
    let slant = if style.italic { 0.18 } else { 0.0 };
    let place = |x: f64, y: f64| {
        let x = x * flip;
        [at[0] + x * cos + y * sin, at[1] - x * sin + y * cos]
    };
    for (n, line) in lines.iter().enumerate() {
        let width = line_width(&mut b.fonts, line, style);
        let base = first + n as f64 * step;
        // The free space after the last letter does not count.
        let gap = 0.2 * style.width;
        let mut x = match style.h {
            -1 => 0.0,
            0 => -(width - gap) / 2.0,
            _ => -(width - gap),
        };
        let mut bar_start = None;
        for (i, m) in line.iter().enumerate() {
            if !b.go(10) {
                return;
            }
            let scale = scale_of(m.script);
            let shift = match m.script {
                1 => 0.5 * style.height,
                -1 => -0.25 * style.height,
                _ => 0.0,
            };
            let (w, h) = (style.width * scale, style.height * scale);
            let point = |p: [f64; 2]| {
                let up = p[1] * h + shift;
                place(x + p[0] * w + up * slant, base - up)
            };
            let own = if style.face.is_none() { b.fonts.stroke(m.c) } else { None };
            let outline = if own.is_none() { b.fonts.outline(m.c, style.face.unwrap_or(0) & !ITALIC) } else { None };
            if let Some(o) = &outline {
                let contours: Vec<Vec<[f64; 2]>> = o.contours.iter().map(|c| c.iter().map(|&p| point(p)).collect()).collect();
                b.area_with_detail(batch, &contours, Rule::NonZero, detail);
            } else if let Some(g) = own.or_else(|| b.fonts.stroke(m.c)) {
                for l in &g.lines {
                    for p in l.windows(2) {
                        b.stroke_with_detail(batch, point(p[0]), point(p[1]), pen, detail);
                    }
                }
            } else if !m.c.is_control() {
                let box_ = [[0.1, 0.0], [0.7, 0.0], [0.7, 1.0], [0.1, 1.0], [0.1, 0.0]];
                for p in box_.windows(2) {
                    b.stroke_with_detail(batch, point(p[0]), point(p[1]), pen, detail);
                }
            }
            let start = x;
            x += advance(&mut b.fonts, m.c, style.face) * w;
            if m.bar && bar_start.is_none() {
                bar_start = Some(start);
            }
            if let Some(from) = bar_start {
                if line.get(i + 1).is_none_or(|next| !next.bar) {
                    let up = style.height * 1.22;
                    let ends = [place(from + up * slant, base - up), place(x - gap + up * slant, base - up)];
                    b.stroke_with_detail(batch, ends[0], ends[1], pen, detail);
                    bar_start = None;
                }
            }
        }
    }
}
