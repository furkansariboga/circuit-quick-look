//! Zoom and move. Points are from the center of the view, y pointing up; in the
//! drawing, y points down.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub min: [f64; 2],
    pub max: [f64; 2],
}

impl Rect {
    pub const EMPTY: Rect = Rect { min: [f64::INFINITY; 2], max: [f64::NEG_INFINITY; 2] };
    pub fn is_empty(&self) -> bool {
        self.min[0] > self.max[0] || self.min[1] > self.max[1]
    }
    pub fn add(&mut self, p: [f64; 2], margin: f64) {
        for k in 0..2 {
            self.min[k] = self.min[k].min(p[k] - margin);
            self.max[k] = self.max[k].max(p[k] + margin);
        }
    }
    pub fn join(&mut self, other: &Rect) {
        if !other.is_empty() {
            self.add(other.min, 0.0);
            self.add(other.max, 0.0);
        }
    }
    pub fn size(&self) -> [f64; 2] {
        if self.is_empty() {
            return [0.0; 2];
        }
        [self.max[0] - self.min[0], self.max[1] - self.min[1]]
    }
    pub fn center(&self) -> [f64; 2] {
        if self.is_empty() {
            return [0.0; 2];
        }
        [(self.max[0] + self.min[0]) / 2.0, (self.max[1] + self.min[1]) / 2.0]
    }
}

/// Points per millimeter. The positions have about this precision.
const MAX_SCALE: f64 = 4000.0;

#[derive(Clone, Debug)]
pub struct Camera {
    pub center: [f64; 2],
    pub scale: f64,
    /// Seen from the back.
    pub mirrored: bool,
    pub view: [f64; 2],
    /// Free space around the drawing: left, right, top, bottom.
    pub margins: [f64; 4],
    bounds: Rect,
    fitted: bool,
}

impl Default for Camera {
    fn default() -> Self {
        let bounds = Rect { min: [-1.0; 2], max: [1.0; 2] };
        Camera { center: [0.0; 2], scale: 1.0, mirrored: false, view: [100.0; 2], margins: [0.0; 4], bounds, fitted: true }
    }
}

impl Camera {
    pub fn set_bounds(&mut self, bounds: Rect) {
        if !bounds.is_empty() {
            self.bounds = bounds;
        }
        self.fit();
    }
    pub fn set_view(&mut self, width: f64, height: f64, margins: [f64; 4]) {
        let positive = |v: f64| if v.is_finite() { v.clamp(1.0, 1e5) } else { 1.0 };
        self.view = [positive(width), positive(height)];
        self.margins = margins.map(|m| if m.is_finite() { m.max(0.0) } else { 0.0 });
        if self.fitted {
            self.fit();
        } else {
            self.limit();
        }
    }
    pub fn fit_scale(&self) -> f64 {
        let size = self.bounds.size();
        let m = self.margins;
        let room = [self.view[0] - m[0] - m[1], self.view[1] - m[2] - m[3]];
        (0..2).map(|k| room[k].max(self.view[k] * 0.3) * 0.94 / size[k].max(0.01)).fold(MAX_SCALE, f64::min)
    }
    fn sign(&self) -> f64 {
        if self.mirrored {
            -1.0
        } else {
            1.0
        }
    }
    pub fn fit(&mut self) {
        self.scale = self.fit_scale();
        let c = self.bounds.center();
        let m = self.margins;
        self.center = [
            c[0] - self.sign() * (m[0] - m[1]) / 2.0 / self.scale,
            c[1] - (m[2] - m[3]) / 2.0 / self.scale,
        ];
        self.fitted = true;
    }
    pub fn is_fitted(&self) -> bool {
        self.fitted
    }
    /// Turns the drawing over, around the middle of the view.
    pub fn set_mirrored(&mut self, mirrored: bool) {
        self.mirrored = mirrored;
        if self.fitted {
            self.fit();
        }
    }
    pub fn to_drawing(&self, x: f64, y: f64) -> [f64; 2] {
        [self.center[0] + self.sign() * x / self.scale, self.center[1] - y / self.scale]
    }
    pub fn to_view(&self, p: [f64; 2]) -> [f64; 2] {
        [(p[0] - self.center[0]) * self.scale * self.sign(), -(p[1] - self.center[1]) * self.scale]
    }
    pub fn pan(&mut self, dx: f64, dy: f64) {
        if !(dx.is_finite() && dy.is_finite()) {
            return;
        }
        self.center[0] -= self.sign() * dx / self.scale;
        self.center[1] += dy / self.scale;
        self.fitted = false;
        self.limit();
    }
    /// What is under the pointer stays there.
    pub fn zoom(&mut self, factor: f64, x: f64, y: f64) {
        if !(factor.is_finite() && factor > 0.0 && x.is_finite() && y.is_finite()) {
            return;
        }
        let fixed = self.to_drawing(x, y);
        let fit = self.fit_scale();
        self.scale = (self.scale * factor).clamp(fit * 0.25, MAX_SCALE.max(fit));
        self.center = [fixed[0] - self.sign() * x / self.scale, fixed[1] + y / self.scale];
        self.fitted = false;
        self.limit();
    }
    /// A part of the drawing always stays in the view.
    fn limit(&mut self) {
        for k in 0..2 {
            let reach = self.view[k] / self.scale * 0.4;
            self.center[k] = self.center[k].clamp(self.bounds.min[k] - reach, self.bounds.max[k] + reach);
        }
    }
}
