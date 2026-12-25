//! Draws a scene without a graphics card: for thumbnails, for tests, and where
//! there is no Metal. Same result as the shaders in the viewer.
use crate::camera::Camera;
use crate::scene::{Color, Scene};
use std::time::{Duration, Instant};

/// Texts that would be smaller than this many pixels are left out.
pub const SMALLEST_TEXT: f64 = 2.5;

/// After this time the picture stays as it is. Ordinary ones need less than 1 %.
const MAX_TIME: Duration = Duration::from_secs(6);

pub struct Options<'a> {
    pub dark: bool,
    /// For each layer.
    pub visible: &'a [bool],
    /// Pixels per point of the camera.
    pub pixels: f64,
    /// The thinnest line, in pixels.
    pub thinnest: f64,
}

struct Canvas {
    width: usize,
    height: usize,
    pixels: Vec<[u8; 3]>,
    painted: Vec<u8>,
    batch: u8,
    color: Color,
    start: Instant,
    /// Rows and pixels since the last look at the clock.
    work: usize,
    late: bool,
}

impl Canvas {
    fn go(&mut self) -> bool {
        self.work += 4;
        if self.work > 4_000_000 {
            self.work = 0;
            self.late |= self.start.elapsed() > MAX_TIME;
        }
        !self.late
    }
    fn span(&mut self, y: usize, x0: f64, x1: f64) {
        // Pixels whose center is inside.
        let first = (x0 - 0.5).ceil().max(0.0) as usize;
        let end = ((x1 - 0.5).floor() + 1.0).clamp(0.0, self.width as f64) as usize;
        let [r, g, b, a] = self.color.map(u32::from);
        self.work += end.saturating_sub(first) + 4;
        for i in y * self.width + first..(y * self.width + end).max(y * self.width + first) {
            if self.painted[i] != self.batch {
                self.painted[i] = self.batch;
                let p = &mut self.pixels[i];
                for (old, new) in p.iter_mut().zip([r, g, b]) {
                    *old = ((new * a + *old as u32 * (255 - a) + 127) / 255) as u8;
                }
            }
        }
    }
    fn rows(&self, top: f64, bottom: f64) -> std::ops::Range<usize> {
        let first = (top - 0.5).ceil().max(0.0) as usize;
        let end = ((bottom - 0.5).floor() + 1.0).clamp(0.0, self.height as f64) as usize;
        first..end.max(first)
    }
    fn capsule(&mut self, a: [f64; 2], b: [f64; 2], r: f64) {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l = dx.hypot(dy);
        let n = if l > 1e-9 { [-dy / l * r, dx / l * r] } else { [0.0; 2] };
        let corners = [[a[0] + n[0], a[1] + n[1]], [b[0] + n[0], b[1] + n[1]], [b[0] - n[0], b[1] - n[1]], [a[0] - n[0], a[1] - n[1]]];
        for y in self.rows(a[1].min(b[1]) - r, a[1].max(b[1]) + r) {
            if !self.go() {
                return;
            }
            let v = y as f64 + 0.5;
            let mut x = [f64::INFINITY, f64::NEG_INFINITY];
            for c in [a, b] {
                let d = v - c[1];
                if d.abs() <= r {
                    let s = (r * r - d * d).sqrt();
                    x = [x[0].min(c[0] - s), x[1].max(c[0] + s)];
                }
            }
            if l > 1e-9 {
                cross(&corners, v, &mut x);
            }
            if x[0] <= x[1] {
                self.span(y, x[0], x[1]);
            }
        }
    }
    fn triangle(&mut self, t: [[f64; 2]; 3]) {
        let top = t[0][1].min(t[1][1]).min(t[2][1]);
        let bottom = t[0][1].max(t[1][1]).max(t[2][1]);
        for y in self.rows(top, bottom) {
            if !self.go() {
                return;
            }
            let mut x = [f64::INFINITY, f64::NEG_INFINITY];
            cross(&t, y as f64 + 0.5, &mut x);
            if x[0] <= x[1] {
                self.span(y, x[0], x[1]);
            }
        }
    }
}

fn cross(polygon: &[[f64; 2]], y: f64, x: &mut [f64; 2]) {
    for (i, a) in polygon.iter().enumerate() {
        let b = polygon[(i + 1) % polygon.len()];
        if (a[1] <= y) != (b[1] <= y) {
            let v = a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            *x = [x[0].min(v), x[1].max(v)];
        }
    }
}

/// Red, green, blue and alpha, the top row first.
pub fn render(scene: &Scene, camera: &Camera, width: u32, height: u32, options: &Options) -> Vec<u8> {
    let (width, height) = (width.clamp(1, 8192) as usize, height.clamp(1, 8192) as usize);
    // Small pictures are cheap, and need it most.
    let fine = match width.max(height) {
        0..=300 => 6,
        301..=600 => 4,
        601..=1100 => 3,
        _ => 2,
    };
    let (w, h) = (width * fine, height * fine);
    let background = if options.dark { scene.background.1 } else { scene.background.0 };
    let mut canvas = Canvas {
        width: w,
        height: h,
        pixels: vec![[background[0], background[1], background[2]]; w * h],
        painted: vec![0; w * h],
        batch: 0,
        color: background,
        start: Instant::now(),
        work: 0,
        late: false,
    };
    let scale = camera.scale * options.pixels * fine as f64;
    let sign = if camera.mirrored { -1.0 } else { 1.0 };
    let shift = [scene.origin[0] - camera.center[0], scene.origin[1] - camera.center[1]];
    let place = |p: [f32; 2]| {
        [(p[0] as f64 + shift[0]) * scale * sign + w as f64 / 2.0, (p[1] as f64 + shift[1]) * scale + h as f64 / 2.0]
    };
    let smallest = SMALLEST_TEXT * fine as f64;
    let too_small = |detail: f32| detail > 0.0 && (detail as f64) * scale < smallest;
    for i in scene.order(camera.mirrored) {
        let b = &scene.batches[i];
        if canvas.late {
            break;
        }
        if !options.visible.get(b.layer).copied().unwrap_or(true) {
            continue;
        }
        if canvas.batch == 255 {
            canvas.painted.fill(0);
            canvas.batch = 0;
        }
        canvas.batch += 1;
        canvas.color = if options.dark { b.dark } else { b.light };
        if let Some(p) = b.image.map(|i| &scene.pictures[i]) {
            let (min, max) = (place(p.min), place(p.max));
            for y in canvas.rows(min[1], max[1]) {
                if !canvas.go() {
                    break;
                }
                let v = (((y as f64 + 0.5 - min[1]) / (max[1] - min[1])) * p.height as f64) as usize;
                for x in 0..w {
                    let u = (x as f64 + 0.5 - min[0]) / (max[0] - min[0]);
                    if (0.0..1.0).contains(&u) {
                        let at = (v.min(p.height as usize - 1) * p.width as usize + (u * p.width as f64) as usize) * 4;
                        canvas.color = [p.pixels[at], p.pixels[at + 1], p.pixels[at + 2], p.pixels[at + 3]];
                        canvas.span(y, x as f64, x as f64 + 1.0);
                    }
                }
            }
            continue;
        }
        for t in scene.vertices[b.vertices.clone()].chunks_exact(3) {
            if canvas.go() && !too_small(t[0].detail) {
                canvas.triangle([place(t[0].p), place(t[1].p), place(t[2].p)]);
            }
        }
        let thinnest = options.thinnest * fine as f64 / 2.0;
        for s in &scene.segments[b.segments.clone()] {
            if canvas.go() && !too_small(s.detail) {
                canvas.capsule(place(s.a), place(s.b), (s.radius as f64 * scale).max(thinnest));
            }
        }
    }
    let mut out = Vec::with_capacity(width * height * 4);
    let n = (fine * fine) as u32;
    for y in 0..height {
        for x in 0..width {
            let mut sum = [0u32; 3];
            for v in 0..fine {
                let start = (y * fine + v) * w + x * fine;
                for p in &canvas.pixels[start..start + fine] {
                    for k in 0..3 {
                        sum[k] += p[k] as u32;
                    }
                }
            }
            out.extend(sum.map(|s| ((s + n / 2) / n) as u8));
            out.push(255);
        }
    }
    out
}
