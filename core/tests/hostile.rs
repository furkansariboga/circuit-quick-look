//! Damaged and malicious files give a message or an incomplete drawing, soon,
//! and never a panic.
mod common;
use circuit_core::camera::Camera;
use circuit_core::error::{Error, Lang};
use circuit_core::raster::{render, Options};
use common::*;
use std::time::{Duration, Instant};

/// Reads, draws and paints. Everything in the result has to be a finite number.
fn try_all(data: &[u8]) -> Result<(), Error> {
    let start = Instant::now();
    let result = draw_item(data, 0);
    if let Ok(d) = &result {
        let s = &d.scene;
        for v in s.segments.iter().flat_map(|s| [s.a[0], s.a[1], s.b[0], s.b[1], s.radius, s.detail]) {
            assert!(v.is_finite());
        }
        assert!(s.segments.iter().all(|s| s.radius >= 0.0));
        assert!(s.vertices.iter().all(|v| v.p[0].is_finite() && v.p[1].is_finite()));
        assert!(!s.bounds.is_empty() && s.bounds.size().iter().all(|v| v.is_finite()));
        let mut camera = Camera::default();
        camera.set_view(64.0, 64.0, [0.0; 4]);
        camera.set_bounds(s.bounds);
        let visible: Vec<bool> = s.layers.iter().map(|l| l.visible).collect();
        for mirrored in [false, true] {
            camera.set_mirrored(mirrored);
            render(s, &camera, 64, 64, &Options { dark: mirrored, visible: &visible, pixels: 1.0, thinnest: 1.0 });
        }
    }
    assert!(start.elapsed() < Duration::from_secs(20), "took {:?}", start.elapsed());
    result.map(|_| ())
}

#[test]
fn not_a_drawing() {
    let cases: [(&[u8], Error); 9] = [
        (b"", Error::Empty),
        (b" \n\t ", Error::Empty),
        (b"EESchema Schematic File Version 4", Error::Legacy),
        (b"PCBNEW-BOARD Version 1", Error::Legacy),
        (b"(kicad_wks (version 1))", Error::NotSupported),
        (b"(kicad_pcb (version 20240108)", Error::Damaged(1)),
        (b"(kicad_pcb\n\"abc", Error::Damaged(2)),
        (b"(kicad_pcb)", Error::Nothing),
        (b"(kicad_symbol_lib (version 1))", Error::Nothing),
    ];
    for (data, expected) in cases {
        let text = String::from_utf8_lossy(data).into_owned();
        assert_eq!(try_all(data), Err(expected), "{text}");
    }
    for data in [&b"\0\0\0\0"[..], b"hello", b"PK\x03\x04", b"\xff\xfe(\0k\0", b"<?xml version=\"1.0\"?>", b")"] {
        assert!(try_all(data).is_err());
    }
}

#[test]
fn messages() {
    use Error::*;
    for e in [Cancelled, CannotRead, Empty, TooLarge, TooDeep, Damaged(7), Legacy, NotSupported, Nothing] {
        let (en, tr) = (e.message(Lang::English), e.message(Lang::Turkish));
        assert!(en.len() > 5 && en != tr);
    }
    assert!(Damaged(7).message(Lang::English).contains('7'));
}

#[test]
fn byte_order_mark() {
    for name in SAMPLES {
        let mut data = b"\xef\xbb\xbf".to_vec();
        data.extend(sample(name));
        assert_eq!(try_all(&data), Ok(()), "{name}");
    }
}

#[test]
fn deep_nesting() {
    for n in [200, 100_000, 5_000_000] {
        let mut data = b"(kicad_pcb ".to_vec();
        data.extend(std::iter::repeat_n(b'(', n));
        assert_eq!(try_all(&data), Err(Error::TooDeep));
        data.extend(std::iter::repeat_n(b')', n + 1));
        assert_eq!(try_all(&data), Err(Error::TooDeep));
    }
}

#[test]
fn huge_and_odd_numbers() {
    let numbers = ["1e308", "-1e308", "nan", "inf", "1e-300", "99999", "-99999", "0", "4294967296", "x", "-0", "1e5", ""];
    for a in numbers {
        for b in numbers {
            let _ = try_all(
                format!(
                    r#"(kicad_pcb (version {a}) (layers (0 "F.Cu" signal) ({a} "B.Cu" signal)) (gr_line (start 0 0) (end 1 1) (layer "F.Cu") (width {b}))
                (gr_arc (start {a} 0) (mid 1 {b}) (end 0 0) (layer "F.Cu") (width 1)) (gr_arc (start {a} {b}) (end 1 1) (angle {b}) (layer "F.Cu"))
                (gr_circle (center {a} {b}) (end {b} {a}) (layer "F.Cu") (width {a})) (segment (start {a} {b}) (end {b} 1) (width {b}) (layer "F.Cu"))
                (gr_curve (pts (xy {a} 0) (xy 0 {b}) (xy {b} {b}) (xy 1 1)) (layer "F.Cu") (width 0.1) (stroke (width {b}) (type dash)))
                (gr_text "a^{{b}}~{{c}}" (at {a} {b} {b}) (layer "F.Cu") (effects (font (size {b} {a}) (thickness {a}))))
                (footprint "f" (layer "F.Cu") (at {a} {b} {a}) (pad "1" thru_hole roundrect (at {b} 0 {b}) (size {a} {b}) (drill oval {b} {a} (offset {a} {b}))
                  (roundrect_rratio {b}) (chamfer_ratio {a}) (chamfer top_left) (layers "*.Cu")) (pad "2" smd trapezoid (at 1 1) (size {b} {b}) (rect_delta {a} {b}) (layers "F.Cu")))
                (dimension (type aligned) (layer "F.Cu") (pts (xy {a} {b}) (xy 1 1)) (height {b}) (format (units {a}) (precision {b})) (style (thickness {a}) (arrow_length {b})))
                (via (at {b} {a}) (size {a}) (drill {b}) (layers "F.Cu" "B.Cu")))"#
                )
                .as_bytes(),
            );
            let _ = try_all(
                format!(
                    r#"(kicad_sch (version {a}) (paper "User" {a} {b}) (lib_symbols (symbol "X" (pin_names (offset {a})) (symbol "X_1_1"
                (pin input line (at {a} {b} {b}) (length {a}) (name "n" (effects (font (size {b} {a})))) (number "1" (effects (font (size {a} {a})))))
                (arc (start {a} 0) (mid {b} 1) (end 0 0) (stroke (width {a}) (type dot))) (circle (center {a} 0) (radius {b})))))
                (symbol (lib_id "X") (at {a} {b} {a}) (unit {a})) (wire (pts (xy {a} {b}) (xy 0 0)) (stroke (width {b}) (type dash_dot)))
                (label "l" (at {a} {b} {a}) (effects (font (size {a} {b})))) (bus_entry (at {a} {b}) (size {b} {a})) (sheet (at {a} {b}) (size {a} {b}))
                (text_box "some words here" (at {a} 0 0) (size {b} 5) (effects (font (size {b} 1)))))"#
                )
                .as_bytes(),
            );
        }
    }
}

#[test]
fn many_dashes_and_long_texts() {
    let lines: String = (0..2000).map(|i| format!("(gr_line (start -99999 {i}) (end 99999 {i}) (stroke (width 0.0001) (type dash)) (layer \"F.Cu\"))")).collect();
    let _ = try_all(format!("(kicad_pcb (layers (0 \"F.Cu\" signal)) {lines})").as_bytes());
    let word = "W".repeat(3_000_000);
    let _ = try_all(format!("(kicad_pcb (layers (0 \"F.Cu\" signal)) (gr_text \"{word}\" (at 0 0) (layer \"F.Cu\")))").as_bytes());
    let _ = try_all(format!("(kicad_sch (text_box \"{}\" (at 0 0 0) (size 0.01 1)))", "a ".repeat(500_000)).as_bytes());
    let _ = try_all(format!("(kicad_pcb (gr_text \"{}\" (at 0 0) (layer \"F.Cu\")))", "~{".repeat(200_000)).as_bytes());
}

#[test]
fn a_tangle_as_area() {
    // Every edge crosses every other one.
    let mut points = String::new();
    for i in 0..20_000u64 {
        points += &format!("(xy {} {})", i * 7919 % 10_007, i * 104_729 % 10_009);
    }
    let area = format!("(kicad_pcb (layers (0 \"F.Cu\" signal)) (gr_poly (pts {points}) (fill solid) (layer \"F.Cu\") (width 0)))");
    let _ = try_all(area.as_bytes());
}

#[test]
fn symbols_that_contain_themselves() {
    for text in [
        r#"(kicad_symbol_lib (symbol "A" (extends "A")))"#,
        r#"(kicad_symbol_lib (symbol "A" (extends "B")) (symbol "B" (extends "A")))"#,
        r#"(kicad_symbol_lib (symbol "A" (extends "C")))"#,
        r#"(kicad_sch (lib_symbols (symbol "A" (extends "A"))) (symbol (lib_id "A") (at 0 0 0)))"#,
        r#"(kicad_pcb (property "A" "${A}${A}") (gr_text "${A}" (at 0 0) (layer "F.SilkS")))"#,
    ] {
        let _ = try_all(text.as_bytes());
    }
}

#[test]
fn cut_off_anywhere() {
    for name in SAMPLES {
        let data = sample(name);
        for i in 0..60 {
            let cut = &data[..data.len() * i / 60];
            assert!(try_all(cut).is_err(), "{name} with {} bytes", cut.len());
        }
    }
}

struct Random(u64);
impl Random {
    fn next(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }
}

#[test]
fn random_changes() {
    let mut random = Random(0x2545_f491_4f6c_dd1d);
    let (mut read, mut refused) = (0, 0);
    for name in SAMPLES {
        let original = sample(name);
        let words: Vec<&[u8]> = original.split(|c| c.is_ascii_whitespace() || b"()".contains(c)).filter(|w| !w.is_empty()).collect();
        for _ in 0..150 {
            let mut data = original.clone();
            for _ in 0..1 + random.next(12) {
                let at = random.next(data.len());
                match random.next(6) {
                    0 => data[at] = random.next(256) as u8,
                    1 => {
                        let end = (at + random.next(200)).min(data.len());
                        data.drain(at..end);
                    }
                    2 => {
                        let part = data[at..(at + random.next(2000)).min(data.len())].to_vec();
                        let to = random.next(data.len());
                        data.splice(to..to, part);
                    }
                    // Another word of the file in the place of this one: this stays readable.
                    _ => {
                        let stops = |c: &u8| c.is_ascii_whitespace() || b"()".contains(c);
                        let from = data[..at].iter().rposition(stops).map_or(0, |i| i + 1);
                        let to = data[at..].iter().position(stops).map_or(data.len(), |i| at + i);
                        if from < to {
                            data.splice(from..to, words[random.next(words.len())].iter().copied());
                        }
                    }
                }
            }
            match try_all(&data) {
                Ok(()) => read += 1,
                Err(_) => refused += 1,
            }
        }
    }
    assert!(read > 50 && refused > 50, "{read} read, {refused} refused");
}

#[test]
fn stops_when_asked() {
    use circuit_core::document::Document;
    let data = sample("sensor-node.kicad_pcb");
    assert_eq!(Document::parse(data.clone(), "a", &|| true).err(), Some(Error::Cancelled));
    let document = Document::parse(data, "a", &|| false).unwrap();
    assert_eq!(document.draw(0, Lang::English, None, None, &|| true).err(), Some(Error::Cancelled));
    let library = Document::parse(sample("symbols.kicad_sym"), "a", &|| false).unwrap();
    assert!(library.draw(99, Lang::English, None, None, &|| false).is_err());
}

/// Reads and draws. Stops itself after `limit`, as Finder's thumbnails do.
fn timed(data: String, limit: f64) -> (Result<circuit_core::document::Drawing, Error>, f64) {
    use circuit_core::document::Document;
    let start = Instant::now();
    let late = || start.elapsed().as_secs_f64() > limit;
    let result = Document::parse(data.into_bytes(), "test", &late).and_then(|d| d.draw(0, Lang::English, None, None, &late));
    (result, start.elapsed().as_secs_f64())
}

/// Names 200 copper layers, and every one of them a hundred times.
fn on_all_layers(item: &str) -> String {
    let layers: String = (1..199).map(|i| format!("({i} \"In{i}.Cu\" signal)")).collect();
    format!("(kicad_pcb (layers (0 \"F.Cu\" signal) {layers}) {})", item.replace("ALL", &"\"*.Cu\" ".repeat(100)))
}

fn tangle(n: u64) -> String {
    (0..n).map(|i| format!("(xy {} {})", (i * 7919 % 10_007) as f64 / 100.0, (i * 104_729 % 10_009) as f64 / 100.0)).collect()
}

#[test]
fn one_item_can_be_stopped() {
    // Each of these is one item of the file, and takes much longer than it may.
    let area = format!("(gr_poly (pts {}) (fill solid) (width 0) (layers ALL))", tangle(6000));
    let part = format!("(fp_poly (pts {}) (fill solid) (width 0) (layer \"F.Cu\"))", tangle(6000)).repeat(20);
    let zone = format!("(zone (layer \"F.Cu\") (filled_polygon (pts {})))", tangle(20_000));
    for item in [area, format!("(footprint \"a\" (layer \"F.Cu\") (at 0 0) {part})"), zone] {
        let (result, time) = timed(on_all_layers(&item), 0.3);
        assert_eq!(result.err(), Some(Error::Cancelled));
        assert!(time < 3.0, "{time}");
    }
    let unit = "(symbol \"X_0_1\" (polyline (pts (xy 1 x))))".repeat(30_000);
    let (result, time) = timed(format!("(kicad_symbol_lib (symbol \"X\" (symbol \"X_500_1\") {unit}))"), 0.3);
    assert!(result.is_err() && time < 3.0, "{time}");
    let bad = "(polyline (pts (xy 1 x)))".repeat(1000);
    let placed = "(symbol (lib_id \"X\") (at 9 9 0))".repeat(50_000);
    let (result, time) = timed(format!("(kicad_sch (lib_symbols (symbol \"X\" (symbol \"X_1_1\" {bad}))) {placed})"), 0.3);
    assert_eq!(result.err(), Some(Error::Cancelled));
    assert!(time < 3.0, "{time}");
}

#[test]
fn a_zone_on_many_layers() {
    let points: String = (0..2000).map(|i| format!("(xy {} {})", i % 50, i / 50)).collect();
    let (result, time) = timed(on_all_layers(&format!("(zone (layers ALL) (filled_polygon (pts {points})))")), 20.0);
    // Each layer once: this took gigabytes.
    let one = timed(format!("(kicad_pcb (zone (layer \"F.Cu\") (filled_polygon (pts {points}))))"), 20.0).0.unwrap();
    assert_eq!(result.unwrap().scene.vertices.len(), 199 * one.scene.vertices.len());
    assert!(time < 5.0, "{time}");
}

#[test]
fn names_that_grow() {
    use circuit_core::common::expand;
    let long = "q".repeat(1_000_000);
    assert!(expand(&"${A}".repeat(3000), &|_| Some(long.clone())).len() < 2_000_000);
    assert_eq!(expand("${A}-${B}-${", &|n| (n == "A").then(|| "x".into())), "x-${B}-${");
}

#[test]
fn derived_symbols() {
    // Each looked through its large parent again.
    let units = "(symbol \"P_2_1\")".repeat(20_000);
    let derived: String = (0..20_000).map(|i| format!("(symbol \"D{i}\" (extends \"P\"))")).collect();
    let about = format!("(property \"Description\" \"{}\")", "d".repeat(100_000));
    let text = format!("(kicad_symbol_lib (symbol \"P\" {about} (symbol \"P_1_1\" (pin input line (at 0 0 0) (length 1))) {units}) {derived})");
    let start = Instant::now();
    let document = circuit_core::document::Document::parse(text.into_bytes(), "a", &|| false).unwrap();
    assert!(start.elapsed() < Duration::from_secs(4), "{:?}", start.elapsed());
    assert_eq!(document.items.len(), 20_001);
    assert!(document.items.iter().all(|i| i.description.len() == 500));
}

#[test]
fn covered_many_times() {
    // Little to read, but a graphics card would need minutes for each picture.
    for item in ["(gr_rect (start 0 0) (end 100 100) (fill solid) (layer \"F.Cu\"))", "(gr_line (start 0 0) (end 100 100) (width 100) (layer \"F.Cu\"))"] {
        let result = timed(format!("(kicad_pcb {})", item.repeat(20_000)), 20.0).0;
        assert_eq!(result.err(), Some(Error::TooLarge));
        assert!(timed(format!("(kicad_pcb {})", item.repeat(200)), 20.0).0.is_ok());
    }
}

#[test]
fn an_outline_of_equal_lines() {
    // All ends are at two places. The unused ones were looked for from the beginning.
    let line = "(gr_line (start 0 0) (end 0 9) (width 0.1) (layer \"Edge.Cuts\"))(gr_line (start 0 9) (end 0 0) (width 0.1) (layer \"Edge.Cuts\"))";
    let lines = line.repeat(49_000);
    let (_, time) = timed(format!("(kicad_pcb {lines})"), 20.0);
    assert!(time < 3.0, "{time}");
}

#[test]
fn many_edges_from_one_height() {
    // They came in the worst order, and each was put in its place one by one.
    let teeth: String = (0..60_000u64).map(|i| i * 48_271 % 60_013).map(|x| format!("(xy {0} 0) (xy {0}.5 9)", x)).collect();
    let (_, time) = timed(format!("(kicad_pcb (gr_poly (pts {teeth}) (fill solid) (width 0) (layer \"F.Cu\")))"), 1.0);
    assert!(time < 5.0, "{time}");
}

#[test]
fn many_pictures() {
    use circuit_core::common::Decoded;
    use circuit_core::document::Document;
    let calls = std::cell::Cell::new(0);
    let source = |_: &[u8]| {
        calls.set(calls.get() + 1);
        Some(Decoded { width: 1000, height: 1000, pixels: vec![200; 4_000_000], original: [1000.0; 2], ppi: 300.0 })
    };
    let text = format!("(kicad_sch {})", "(image (at 50 50) (data \"AAAA\"))".repeat(500));
    let document = Document::parse(text.into_bytes(), "a", &|| false).unwrap();
    let drawing = document.draw(0, Lang::English, None, Some(&source), &|| false).unwrap();
    assert!(calls.get() < 60, "{}", calls.get());
    assert!(drawing.note.contains("can't be shown"));
}
