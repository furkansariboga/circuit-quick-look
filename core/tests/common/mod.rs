#![allow(dead_code)]
use circuit_core::camera::Camera;
use circuit_core::document::{Document, Drawing};
use circuit_core::error::{Error, Lang};
use circuit_core::raster::{render, Options};
use std::path::PathBuf;

pub fn sample(name: &str) -> Vec<u8> {
    std::fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../samples").join(name)).unwrap()
}
pub const SAMPLES: [&str; 5] =
    ["sensor-node.kicad_pcb", "sensor-node.kicad_sch", "connector.kicad_mod", "symbols.kicad_sym", "old-format.kicad_pcb"];

pub fn draw_item(data: &[u8], index: usize) -> Result<Drawing, Error> {
    Document::parse(data.to_vec(), "test", &|| false)?.draw(index, Lang::English, None, None, &|| false)
}
pub fn draw(text: &str) -> Drawing {
    draw_item(text.as_bytes(), 0).unwrap_or_else(|e| panic!("{} in {text}", e.message(Lang::English)))
}

/// Looks at places of a drawing, in the coordinates of the file.
pub struct Look<'a> {
    drawing: &'a Drawing,
    visible: Vec<bool>,
    back: bool,
}
impl<'a> Look<'a> {
    /// With only the given layers.
    pub fn at(drawing: &'a Drawing, layers: &[&str]) -> Self {
        for name in layers {
            assert!(drawing.scene.layers.iter().any(|l| l.name == *name), "no layer {name}");
        }
        let visible = drawing.scene.layers.iter().map(|l| layers.contains(&l.name.as_str())).collect();
        Look { drawing, visible, back: false }
    }
    pub fn all(drawing: &'a Drawing) -> Self {
        Look { drawing, visible: vec![true; drawing.scene.layers.len()], back: false }
    }
    pub fn behind(mut self) -> Self {
        self.back = true;
        self
    }
    /// The color there, painted large.
    pub fn color(&self, x: f64, y: f64) -> [u8; 3] {
        let mut camera = Camera::default();
        (camera.scale, camera.mirrored, camera.view, camera.center) = (100.0, self.back, [8.0; 2], [x, y]);
        let options = Options { dark: false, visible: &self.visible, pixels: 1.0, thinnest: 0.0 };
        let pixels = render(&self.drawing.scene, &camera, 8, 8, &options);
        let i = (4 * 8 + 4) * 4;
        [pixels[i], pixels[i + 1], pixels[i + 2]]
    }
    /// Is there something else than the background?
    pub fn hit(&self, x: f64, y: f64) -> bool {
        self.color(x, y) != self.drawing.scene.background.0[..3]
    }
    #[track_caller]
    pub fn check(&self, inside: &[[f64; 2]], outside: &[[f64; 2]]) {
        for p in inside {
            assert!(self.hit(p[0], p[1]), "nothing at {p:?}");
        }
        for p in outside {
            assert!(!self.hit(p[0], p[1]), "something at {p:?}");
        }
    }
}
