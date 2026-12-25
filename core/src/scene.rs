//! What is drawn: thick lines with round ends, and triangles, in batches that
//! are painted one after another. Within a batch each pixel is painted once, so
//! things that overlap in it look like one piece, also when it is translucent.
use crate::camera::Rect;
use crate::error::Error;
use crate::fill::{fill, Rule};
use crate::text::Fonts;
use std::collections::HashMap;
use std::time::{Duration, Instant};

pub type Color = [u8; 4];

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Segment {
    pub a: [f32; 2],
    pub b: [f32; 2],
    /// Half of the width. 0 is a line that is always as thin as possible.
    pub radius: f32,
    /// If this height is too small to be read on the screen, it is left out. 0: never.
    pub detail: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vertex {
    pub p: [f32; 2],
    pub detail: f32,
}

pub const FRONT: u8 = 1;
pub const BACK: u8 = 2;

pub struct Layer {
    pub name: String,
    pub light: Color,
    pub dark: Color,
    pub visible: bool,
    /// The position from the bottom to the top, seen from the front.
    pub level: i32,
    /// The same, seen from the back.
    pub level_back: i32,
    pub views: u8,
    /// The user can switch it.
    pub listed: bool,
}

pub struct Batch {
    pub layer: usize,
    /// Within its layer.
    pub level: i32,
    pub light: Color,
    pub dark: Color,
    pub segments: std::ops::Range<usize>,
    pub vertices: std::ops::Range<usize>,
    pub image: Option<usize>,
}

/// Decoded, with 8 bits for each of red, green, blue and alpha.
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    /// Where its corners are: top left and bottom right.
    pub min: [f32; 2],
    pub max: [f32; 2],
}

pub struct Scene {
    pub origin: [f64; 2],
    pub bounds: Rect,
    pub background: (Color, Color),
    pub layers: Vec<Layer>,
    pub batches: Vec<Batch>,
    pub segments: Vec<Segment>,
    pub vertices: Vec<Vertex>,
    pub pictures: Vec<Picture>,
    pub two_sided: bool,
}

impl Scene {
    /// The batches to paint from one side, in this order.
    pub fn order(&self, back: bool) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.batches.len()).collect();
        let key = |i: usize| {
            let b = &self.batches[i];
            let l = &self.layers[b.layer];
            (if back { l.level_back } else { l.level }, b.layer, b.level)
        };
        order.retain(|&i| self.layers[self.batches[i].layer].views & if back { BACK } else { FRONT } != 0);
        order.sort_by_key(|&i| key(i));
        order
    }
}

/// In corners of triangles. A line takes the memory of two.
const MAX_ELEMENTS: usize = 20_000_000;
const LINE: usize = 2;
/// A drawing that is not ready after this time never will be.
const MAX_TIME: Duration = Duration::from_secs(20);
/// All pictures together, in bytes. One has at most 16 MB.
const MAX_PICTURES: usize = 200_000_000;
/// How often the elements may cover the whole drawing. Large real boards have
/// less than 1 % of this, and a graphics card stops to answer at far more.
const MAX_COVERS: f64 = 3000.0;

/// Asks now and then whether to go on, so that no single item of a file can keep
/// the reader busy.
pub struct Watch<'f> {
    cancelled: &'f (dyn Fn() -> bool + Sync),
    start: Instant,
    work: usize,
    next: usize,
    stopped: Option<Error>,
}

impl<'f> Watch<'f> {
    pub fn new(cancelled: &'f (dyn Fn() -> bool + Sync)) -> Self {
        Watch { cancelled, start: Instant::now(), work: 0, next: 0, stopped: None }
    }
    /// Counts `n` small steps. False: stop.
    pub fn go(&mut self, n: usize) -> bool {
        self.work += n + 1;
        if self.work > self.next && self.stopped.is_none() {
            self.next = self.work + 200_000;
            self.stopped = self.ask();
        }
        self.stopped.is_none()
    }
    /// The same without counting, from any thread.
    fn ask(&self) -> Option<Error> {
        if (self.cancelled)() {
            Some(Error::Cancelled)
        } else {
            (self.start.elapsed() > MAX_TIME).then_some(Error::TooLarge)
        }
    }
    pub fn check(&self) -> Result<(), Error> {
        self.stopped.clone().map_or(Ok(()), Err)
    }
}

struct Pending {
    layer: usize,
    level: i32,
    light: Color,
    dark: Color,
    segments: Vec<Segment>,
    vertices: Vec<Vertex>,
    image: Option<usize>,
}

pub struct Builder<'f> {
    pub layers: Vec<Layer>,
    batches: Vec<Pending>,
    known: HashMap<(usize, i32), usize>,
    pictures: Vec<Picture>,
    origin: [f64; 2],
    pub bounds: Rect,
    pub fonts: Fonts<'f>,
    pub watch: Watch<'f>,
    count: usize,
    picture_bytes: usize,
    pub overflow: bool,
    /// Texts smaller than this on the screen are left out. Off for page texts.
    pub detail: f32,
}

/// How far a drawn curve may be from the real one, in millimeters.
const TOLERANCE: f64 = 0.002;

pub fn arc_steps(radius: f64, sweep: f64) -> usize {
    if radius <= TOLERANCE {
        return 1;
    }
    let step = 2.0 * (1.0 - TOLERANCE.min(radius * 0.02) / radius).acos();
    ((sweep.abs() / step).ceil() as usize).clamp(1, 720)
}

/// The points of an arc. Angles in radians, in the direction from x to y.
pub fn arc_points(center: [f64; 2], radius: f64, start: f64, sweep: f64) -> Vec<[f64; 2]> {
    let n = arc_steps(radius, sweep);
    (0..=n)
        .map(|i| {
            let (s, c) = (start + sweep * i as f64 / n as f64).sin_cos();
            [center[0] + radius * c, center[1] + radius * s]
        })
        .collect()
}

/// The arc through three points. A straight line if there is none.
pub fn arc_through(a: [f64; 2], m: [f64; 2], b: [f64; 2]) -> Vec<[f64; 2]> {
    let close = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-7;
    if close(a, b) && !close(a, m) {
        // A full circle, with m opposite to the start.
        let c = [(a[0] + m[0]) / 2.0, (a[1] + m[1]) / 2.0];
        let start = (a[1] - c[1]).atan2(a[0] - c[0]);
        return arc_points(c, (a[0] - c[0]).hypot(a[1] - c[1]), start, std::f64::consts::TAU);
    }
    let (bx, by) = (m[0] - a[0], m[1] - a[1]);
    let (cx, cy) = (b[0] - a[0], b[1] - a[1]);
    let d = 2.0 * (bx * cy - by * cx);
    let span = bx.hypot(by).max(cx.hypot(cy));
    if d.abs() <= 1e-9 * span * span {
        return vec![a, m, b];
    }
    let (b2, c2) = (bx * bx + by * by, cx * cx + cy * cy);
    let u = [(cy * b2 - by * c2) / d, (bx * c2 - cx * b2) / d];
    let center = [a[0] + u[0], a[1] + u[1]];
    let radius = u[0].hypot(u[1]);
    if radius > 1e6 {
        return vec![a, m, b];
    }
    let angle = |p: [f64; 2]| (p[1] - center[1]).atan2(p[0] - center[0]);
    let (start, middle, end) = (angle(a), angle(m), angle(b));
    let tau = std::f64::consts::TAU;
    let to_middle = (middle - start).rem_euclid(tau);
    let to_end = (end - start).rem_euclid(tau);
    let sweep = if to_middle <= to_end { to_end } else { to_end - tau };
    let mut points = arc_points(center, radius, start, sweep);
    // The ends are known better than the center.
    points[0] = a;
    *points.last_mut().unwrap() = b;
    points
}

pub fn bezier(p: [[f64; 2]; 4]) -> Vec<[f64; 2]> {
    let length: f64 = p.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum();
    let n = ((length / 0.05).sqrt() * 4.0).ceil().clamp(4.0, 200.0) as usize;
    (0..=n)
        .map(|i| {
            let t = i as f64 / n as f64;
            let s = 1.0 - t;
            let w = [s * s * s, 3.0 * s * s * t, 3.0 * s * t * t, t * t * t];
            [0, 1].map(|k| (0..4).map(|j| w[j] * p[j][k]).sum())
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Line {
    Solid,
    Dash,
    Dot,
    DashDot,
    DashDotDot,
}

impl<'f> Builder<'f> {
    pub fn new(origin: [f64; 2], fonts: Fonts<'f>, cancelled: &'f (dyn Fn() -> bool + Sync)) -> Self {
        Builder {
            layers: Vec::new(),
            batches: Vec::new(),
            known: HashMap::new(),
            pictures: Vec::new(),
            origin,
            bounds: Rect::EMPTY,
            fonts,
            watch: Watch::new(cancelled),
            count: 0,
            picture_bytes: 0,
            overflow: false,
            detail: 0.0,
        }
    }
    /// Counts `n` small steps. False: stop, `check` knows why.
    pub fn go(&mut self, n: usize) -> bool {
        self.watch.go(n) && !self.overflow
    }
    pub fn check(&self) -> Result<(), Error> {
        self.watch.check()?;
        if self.overflow {
            return Err(Error::TooLarge);
        }
        Ok(())
    }
    pub fn layer(&mut self, layer: Layer) -> usize {
        self.layers.push(layer);
        self.layers.len() - 1
    }
    /// Finds or makes a batch. Without colors, it has those of the layer.
    pub fn batch(&mut self, layer: usize, level: i32, colors: Option<(Color, Color)>) -> usize {
        if let Some(&known) = self.known.get(&(layer, level)) {
            return known;
        }
        let (light, dark) = colors.unwrap_or((self.layers[layer].light, self.layers[layer].dark));
        self.batches.push(Pending { layer, level, light, dark, segments: Vec::new(), vertices: Vec::new(), image: None });
        self.known.insert((layer, level), self.batches.len() - 1);
        self.batches.len() - 1
    }
    fn local(&self, p: [f64; 2]) -> [f32; 2] {
        [(p[0] - self.origin[0]) as f32, (p[1] - self.origin[1]) as f32]
    }
    fn room(&mut self, n: usize) -> bool {
        self.count += n;
        self.overflow |= self.count > MAX_ELEMENTS;
        self.go(n)
    }
    pub fn line(&mut self, batch: usize, a: [f64; 2], b: [f64; 2], width: f64) {
        self.stroke_with_detail(batch, a, b, width, 0.0);
    }
    pub fn stroke_with_detail(&mut self, batch: usize, a: [f64; 2], b: [f64; 2], width: f64, detail: f64) {
        if !self.room(LINE) || !(a[0] + a[1] + b[0] + b[1]).is_finite() {
            return;
        }
        let radius = if width.is_finite() { (width / 2.0).clamp(0.0, 1e4) } else { 0.0 };
        self.bounds.add(a, radius);
        self.bounds.add(b, radius);
        let segment = Segment { a: self.local(a), b: self.local(b), radius: radius as f32, detail: detail as f32 };
        self.batches[batch].segments.push(segment);
    }
    pub fn polyline(&mut self, batch: usize, points: &[[f64; 2]], width: f64) {
        if points.len() == 1 {
            self.line(batch, points[0], points[0], width);
        }
        for w in points.windows(2) {
            if !self.go(0) {
                return;
            }
            self.line(batch, w[0], w[1], width);
        }
    }
    pub fn styled(&mut self, batch: usize, points: &[[f64; 2]], width: f64, style: Line) {
        let w = width.max(0.05);
        let (dash, gap, dot) = (w * 10.0, w * 4.0, w * 0.1);
        let pattern: &[f64] = match style {
            Line::Solid => return self.polyline(batch, points, width),
            Line::Dash => &[dash, gap],
            Line::Dot => &[dot, gap],
            Line::DashDot => &[dash, gap, dot, gap],
            Line::DashDotDot => &[dash, gap, dot, gap, dot, gap],
        };
        let (mut step, mut left) = (0, pattern[0]);
        for p in points.windows(2) {
            if !self.go(0) {
                return;
            }
            let (a, b) = (p[0], p[1]);
            let length = (b[0] - a[0]).hypot(b[1] - a[1]);
            if length / w > 20_000.0 {
                self.line(batch, a, b, width);
                continue;
            }
            let at = |t: f64| [a[0] + (b[0] - a[0]) * t / length, a[1] + (b[1] - a[1]) * t / length];
            let mut t = 0.0;
            while t < length && self.go(0) {
                let end = (t + left).min(length);
                if step % 2 == 0 {
                    self.line(batch, at(t), at(end), width);
                }
                left -= end - t;
                t = end;
                if left <= 1e-9 {
                    step = (step + 1) % pattern.len();
                    left = pattern[step];
                }
            }
        }
    }
    pub fn disc(&mut self, batch: usize, center: [f64; 2], radius: f64) {
        self.line(batch, center, center, radius * 2.0);
    }
    pub fn circle(&mut self, batch: usize, center: [f64; 2], radius: f64, width: f64) {
        self.polyline(batch, &arc_points(center, radius, 0.0, std::f64::consts::TAU), width);
    }
    pub fn quad(&mut self, batch: usize, q: [[f64; 2]; 4]) {
        self.vertices(batch, &[q[0], q[1], q[2], q[0], q[2], q[3]], 0.0);
        // If it is narrower than a pixel, its middle is still seen.
        let middle = |i: usize, k: usize| [(q[i][0] + q[k][0]) / 2.0, (q[i][1] + q[k][1]) / 2.0];
        let lines = [[middle(3, 0), middle(1, 2)], [middle(0, 1), middle(2, 3)]];
        let [a, b] = lines.map(|l| (l[1][0] - l[0][0]).hypot(l[1][1] - l[0][1]));
        if a.min(b) < NARROW {
            let l = lines[(b > a) as usize];
            self.line(batch, l[0], l[1], 0.0);
        }
    }
    pub fn vertices(&mut self, batch: usize, points: &[[f64; 2]], detail: f64) {
        if !self.room(points.len()) || points.iter().any(|p| !(p[0] + p[1]).is_finite()) {
            return;
        }
        for &p in points {
            self.bounds.add(p, 0.0);
            let v = Vertex { p: self.local(p), detail: detail as f32 };
            self.batches[batch].vertices.push(v);
        }
    }
    pub fn area(&mut self, batch: usize, contours: &[Vec<[f64; 2]>], rule: Rule) {
        self.area_with_detail(batch, contours, rule, 0.0);
    }
    pub fn area_with_detail(&mut self, batch: usize, contours: &[Vec<[f64; 2]>], rule: Rule, detail: f64) {
        if contours.iter().flatten().any(|p| !(p[0] + p[1]).is_finite()) {
            return;
        }
        let origin = self.origin;
        let mut made: Vec<Vertex> = Vec::new();
        let corners = contours.iter().map(Vec::len).sum();
        if !self.go(corners) {
            return;
        }
        let limit = MAX_ELEMENTS.saturating_sub(self.count);
        let mut size = 0.0;
        let watch = &mut self.watch;
        fill(contours, rule, &mut || watch.go(200_000), &mut |t| {
            size += (t.bottom - t.top) * (t.x[1] - t.x[0] + t.x[3] - t.x[2]) / 2.0;
            // One more than there is room for: so the limit is noticed.
            if made.len() <= limit {
                made.extend(triangles(t, origin, detail as f32));
            }
        });
        self.add_filled(batch, &made, contours);
        // What is narrower than a pixel gets a line around it, or it would break up.
        let around: f64 = contours.iter().map(|c| length(c)).sum();
        if detail == 0.0 && size > 0.0 && 2.0 * size < NARROW * around {
            for c in contours {
                self.polyline(batch, c, 0.0);
                if let (Some(&a), Some(&b)) = (c.first(), c.last()) {
                    self.line(batch, b, a, 0.0);
                }
            }
        }
    }
    /// For areas that were cut into triangles elsewhere, by `cut`.
    pub fn add_filled(&mut self, batch: usize, made: &[Vertex], contours: &[Vec<[f64; 2]>]) {
        if !self.room(made.len()) {
            return;
        }
        for &p in contours.iter().flatten() {
            self.bounds.add(p, 0.0);
        }
        self.batches[batch].vertices.extend_from_slice(made);
    }
    pub fn origin(&self) -> [f64; 2] {
        self.origin
    }
    /// Is there memory for another picture?
    pub fn picture_room(&self) -> bool {
        self.picture_bytes < MAX_PICTURES
    }
    pub fn picture(&mut self, layer: usize, picture: Picture) {
        // Also the smallest one takes some work to paint.
        self.picture_bytes += picture.pixels.len() + 200_000;
        let o = self.origin;
        for c in [picture.min, picture.max] {
            self.bounds.add([c[0] as f64 + o[0], c[1] as f64 + o[1]], 0.0);
        }
        self.pictures.push(picture);
        let (light, dark) = (self.layers[layer].light, self.layers[layer].dark);
        let image = Some(self.pictures.len() - 1);
        self.batches.push(Pending { layer, level: -1000, light, dark, segments: Vec::new(), vertices: Vec::new(), image });
    }
    /// The bounds of what is seen at first.
    pub fn visible_bounds(&self) -> Rect {
        let mut bounds = Rect::EMPTY;
        let o = self.origin;
        let place = |p: [f32; 2]| [p[0] as f64 + o[0], p[1] as f64 + o[1]];
        for b in self.batches.iter().filter(|b| self.layers[b.layer].visible) {
            for s in &b.segments {
                bounds.add(place(s.a), s.radius as f64);
                bounds.add(place(s.b), s.radius as f64);
            }
            b.vertices.iter().for_each(|v| bounds.add(place(v.p), 0.0));
            if let Some(p) = b.image.map(|i| &self.pictures[i]) {
                bounds.add(place(p.min), 0.0);
                bounds.add(place(p.max), 0.0);
            }
        }
        if bounds.is_empty() {
            return self.bounds;
        }
        bounds
    }
    pub fn finish(self, background: (Color, Color), bounds: Rect, two_sided: bool) -> Result<Scene, Error> {
        self.check()?;
        let mut scene = Scene {
            origin: self.origin,
            bounds,
            background,
            layers: self.layers,
            batches: Vec::new(),
            segments: Vec::with_capacity(self.batches.iter().map(|b| b.segments.len()).sum()),
            vertices: Vec::with_capacity(self.batches.iter().map(|b| b.vertices.len()).sum()),
            pictures: self.pictures,
            two_sided,
        };
        for b in self.batches {
            let (s, v) = (scene.segments.len(), scene.vertices.len());
            scene.segments.extend(&b.segments);
            scene.vertices.extend(&b.vertices);
            if s == scene.segments.len() && v == scene.vertices.len() && b.image.is_none() {
                continue;
            }
            scene.batches.push(Batch {
                layer: b.layer,
                level: b.level,
                light: b.light,
                dark: b.dark,
                segments: s..scene.segments.len(),
                vertices: v..scene.vertices.len(),
                image: b.image,
            });
        }
        // A layer without anything on it would only be in the way.
        let mut used = vec![false; scene.layers.len()];
        for b in &scene.batches {
            used[b.layer] = true;
        }
        for (layer, used) in scene.layers.iter_mut().zip(used) {
            layer.listed &= used;
        }
        if scene.batches.is_empty() || bounds.is_empty() {
            return Err(Error::Nothing);
        }
        if covers(&scene) > MAX_COVERS {
            return Err(Error::TooLarge);
        }
        Ok(scene)
    }
}

/// Areas with a mean width below this, in millimeters, are kept visible when they
/// are drawn very small.
const NARROW: f64 = 0.4;

fn length(points: &[[f64; 2]]) -> f64 {
    points.windows(2).map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1])).sum()
}

/// How often all elements together cover the visible part of the drawing, about.
fn covers(scene: &Scene) -> f64 {
    let bounds = &scene.bounds;
    let inside = |min: [f32; 2], max: [f32; 2]| {
        let mut part = 1.0;
        for k in 0..2 {
            let (a, b) = (min[k] as f64 + scene.origin[k], max[k] as f64 + scene.origin[k]);
            let common = b.min(bounds.max[k]) - a.max(bounds.min[k]);
            part *= if b > a { (common / (b - a)).clamp(0.0, 1.0) } else { 1.0 };
        }
        part
    };
    let mut sum = 0.0;
    for s in &scene.segments {
        let [min, max] = [f32::min, f32::max].map(|f| [f(s.a[0], s.b[0]), f(s.a[1], s.b[1])]);
        let r = s.radius;
        let length = ((s.b[0] - s.a[0]) as f64).hypot((s.b[1] - s.a[1]) as f64);
        sum += (length + 2.0 * r as f64) * 2.0 * r as f64 * inside([min[0] - r, min[1] - r], [max[0] + r, max[1] + r]);
    }
    for t in scene.vertices.chunks_exact(3) {
        let [a, b, c] = [t[0].p, t[1].p, t[2].p];
        let [min, max] = [f32::min, f32::max].map(|f| [0, 1].map(|k| f(f(a[k], b[k]), c[k])));
        let size = ((b[0] - a[0]) as f64 * (c[1] - a[1]) as f64 - (b[1] - a[1]) as f64 * (c[0] - a[0]) as f64).abs() / 2.0;
        sum += size * inside(min, max);
    }
    let [w, h] = bounds.size();
    let size = w.max(h * 0.05) * h.max(w * 0.05);
    sum / size.max(1e-9)
}

fn triangles(t: crate::fill::Trapezoid, origin: [f64; 2], detail: f32) -> impl Iterator<Item = Vertex> {
    let v = |x: f64, y: f64| Vertex { p: [(x - origin[0]) as f32, (y - origin[1]) as f32], detail };
    let (a, b) = (v(t.x[0], t.top), v(t.x[1], t.top));
    let (c, d) = (v(t.x[2], t.bottom), v(t.x[3], t.bottom));
    let upper = (t.x[1] - t.x[0] > 1e-9).then_some([a, b, d]);
    let lower = (t.x[3] - t.x[2] > 1e-9).then_some([a, d, c]);
    upper.into_iter().chain(lower).flatten()
}

/// Cuts many areas at once, on all processors.
pub fn cut(areas: &[Vec<Vec<[f64; 2]>>], origin: [f64; 2], watch: &Watch) -> Vec<Vec<Vertex>> {
    // Not all of it can be shared between threads.
    let (cancelled, start) = (watch.cancelled, watch.start);
    let stop = || cancelled() || start.elapsed() > MAX_TIME;
    let next = std::sync::atomic::AtomicUsize::new(0);
    let made = std::sync::atomic::AtomicUsize::new(0);
    let results: Vec<std::sync::Mutex<Vec<Vertex>>> = areas.iter().map(|_| Default::default()).collect();
    let relaxed = std::sync::atomic::Ordering::Relaxed;
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get()).min(8).min(areas.len().max(1));
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, relaxed);
                if i >= areas.len() || stop() {
                    break;
                }
                let (mut out, mut counted) = (Vec::new(), 0);
                fill(&areas[i], Rule::NonZero, &mut || !stop() && made.load(relaxed) <= MAX_ELEMENTS, &mut |t| {
                    if out.len() - counted > 50_000 {
                        made.fetch_add(out.len() - counted, relaxed);
                        counted = out.len();
                    }
                    if made.load(relaxed) <= MAX_ELEMENTS {
                        out.extend(triangles(t, origin, 0.0));
                    }
                });
                made.fetch_add(out.len() - counted, relaxed);
                *results[i].lock().unwrap() = out;
            });
        }
    });
    results.into_iter().map(|m| m.into_inner().unwrap()).collect()
}
