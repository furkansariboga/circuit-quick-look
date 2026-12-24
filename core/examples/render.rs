//! Draws a file to a PPM picture, for looking at it while working on the reader:
//! cargo run --release --example render -- in.kicad_pcb out.ppm [width height [dark] [back] [item=N] [zoom=N,x,y]]
use circuit_core::{camera::Camera, document::Document, error::Lang, raster};
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let start = std::time::Instant::now();
    let doc = Document::open(a[0].as_ref(), &|| false).unwrap_or_else(|e| panic!("{}", e.message(Lang::English)));
    let read = start.elapsed();
    let find = |k: &str| a.iter().find_map(|v| v.strip_prefix(k).map(str::to_string));
    let item = find("item=").map_or(0, |n| n.parse().unwrap());
    let d = doc.draw(item, Lang::English, None, None, &|| false).unwrap_or_else(|e| panic!("{}", e.message(Lang::English)));
    let made = start.elapsed();
    let size = |i: usize| a.get(i).and_then(|v| v.parse().ok()).unwrap_or(1200u32);
    let (w, h) = (size(2), size(3));
    let mut camera = Camera::default();
    camera.set_view(w as f64, h as f64, [0.0; 4]);
    camera.set_bounds(d.scene.bounds);
    camera.set_mirrored(a.iter().any(|v| v == "back"));
    if let Some(z) = find("zoom=") {
        let n: Vec<f64> = z.split(',').map(|v| v.parse().unwrap()).collect();
        camera.center = [n[1], n[2]];
        camera.scale *= n[0];
    }
    let visible: Vec<bool> = d.scene.layers.iter().map(|l| l.visible).collect();
    let dark = a.iter().any(|v| v == "dark");
    let pixels = raster::render(&d.scene, &camera, w, h, &raster::Options { dark, visible: &visible, pixels: 1.0, thinnest: 1.0 });
    let mut out = format!("P6 {w} {h} 255\n").into_bytes();
    out.extend(pixels.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]));
    std::fs::write(&a[1], out).unwrap();
    println!("{} | {} | read {read:?}, drawn {:?}, painted {:?}, {} lines, {} corners", d.summary, d.note, made - read, start.elapsed() - made,
        d.scene.segments.len(), d.scene.vertices.len());
}
