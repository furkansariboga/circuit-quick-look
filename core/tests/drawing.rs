//! What the drawings show, at single places.
mod common;
use circuit_core::camera::{Camera, Rect};
use circuit_core::document::Document;
use circuit_core::error::Lang;
use circuit_core::fill::{fill, Rule};
use circuit_core::scene::{arc_through, bezier};
use circuit_core::sexpr::Tree;
use common::*;

const HEAD: &str = r#"(kicad_pcb (version 20240108) (generator "test") (layers (0 "F.Cu" signal) (31 "B.Cu" signal)
  (37 "F.SilkS" user "F.Silkscreen") (36 "B.SilkS" user "B.Silkscreen") (44 "Edge.Cuts" user))"#;
fn board(items: &str) -> circuit_core::document::Drawing {
    draw(&format!("{HEAD} {items})"))
}

#[test]
fn reader() {
    let text = br#"(a "say \"hi\"\n\\ \u" (b 1.5 -2e1 x) (b +.25) () (c yes) "(not a list")"#;
    let tree = Tree::parse(text.to_vec(), &|| false).unwrap();
    let root = tree.root();
    assert_eq!(root.tag(), b"a");
    assert!(root.arg_text(0).starts_with("say \"hi\"\n\\"));
    let b = root.find("b").unwrap();
    assert_eq!((b.num(0), b.num(1), b.num(2)), (Some(1.5), Some(-20.0), None));
    assert_eq!(root.all("b").count(), 2);
    assert_eq!(root.num_of("b"), Some(1.5));
    assert!(root.on("c"));
    // Numbers that can't be a length are no numbers.
    let odd = Tree::parse(b"(a 1e300 nan inf -99999999 5)".to_vec(), &|| false).unwrap();
    assert_eq!((0..5).map(|i| odd.root().num(i)).collect::<Vec<_>>(), [None, None, None, None, Some(5.0)]);
}

#[test]
fn camera() {
    let mut c = Camera::default();
    c.set_view(400.0, 300.0, [100.0, 0.0, 0.0, 40.0]);
    c.set_bounds(Rect { min: [10.0, 20.0], max: [110.0, 60.0] });
    let near = |a: [f64; 2], b: [f64; 2]| assert!((a[0] - b[0]).abs() + (a[1] - b[1]).abs() < 1e-6, "{a:?} {b:?}");
    near(c.to_view([60.0, 40.0]), [50.0, 20.0]); // in the middle of the free space
    let corner = c.to_view([10.0, 20.0]);
    assert!(corner[0] > -100.0 && corner[1] < 150.0);
    for mirrored in [false, true] {
        c.set_mirrored(mirrored);
        c.fit();
        near(c.to_view([60.0, 40.0]), [50.0, 20.0]);
        let place = c.to_drawing(30.0, -20.0);
        c.zoom(3.0, 30.0, -20.0);
        near(c.to_view(place), [30.0, -20.0]);
        c.pan(12.0, 7.0);
        near(c.to_view(place), [42.0, -13.0]);
        for f in [f64::NAN, f64::INFINITY, 0.0, -1.0] {
            c.zoom(f, 0.0, 0.0);
            c.pan(f64::NAN, f);
        }
        assert!(c.center[0].is_finite() && c.scale.is_finite());
    }
    // The drawing can't get lost.
    for _ in 0..100 {
        c.pan(1000.0, 1000.0);
    }
    let p = c.to_view([60.0, 40.0]);
    assert!(p[0].abs() < 200.0 + 60.0 * c.scale && p[1].abs() < 150.0 + 30.0 * c.scale, "{p:?}");
    c.fit();
    assert!(c.is_fitted());
}

#[test]
fn areas() {
    let square = |a: f64, b: f64| vec![[a, a], [b, a], [b, b], [a, b]];
    let area = |contours: &[Vec<[f64; 2]>], rule| {
        let mut sum = 0.0;
        assert!(fill(contours, rule, &mut || true, &mut |t| sum += (t.bottom - t.top) * (t.x[1] - t.x[0] + t.x[3] - t.x[2]) / 2.0));
        sum
    };
    let close = |a: f64, b: f64| assert!((a - b).abs() < 1e-3, "{a} {b}");
    close(area(&[square(0.0, 10.0)], Rule::NonZero), 100.0);
    close(area(&[square(0.0, 10.0), square(2.0, 4.0)], Rule::EvenOdd), 96.0);
    close(area(&[square(0.0, 10.0), square(2.0, 4.0)], Rule::NonZero), 100.0);
    close(area(&[vec![[0.0, 0.0], [10.0, 10.0], [10.0, 0.0], [0.0, 10.0]]], Rule::NonZero), 50.0); // crosses itself
    close(area(&[vec![[0.0, 0.0], [5.0, 0.0]]], Rule::NonZero), 0.0);
}

#[test]
fn curves() {
    let arc = arc_through([1.0, 0.0], [0.0, 1.0], [-1.0, 0.0]);
    assert!(arc.len() > 8 && arc.iter().all(|p| (p[0].hypot(p[1]) - 1.0).abs() < 1e-6 && p[1] > -1e-6));
    let line = arc_through([0.0, 0.0], [1.0, 1.0], [2.0, 2.0]);
    assert_eq!((line[0], line[line.len() - 1]), ([0.0, 0.0], [2.0, 2.0]));
    let b = bezier([[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]]);
    assert!(b.iter().any(|p| (p[0] - 0.5).abs() < 0.05 && (p[1] - 0.75).abs() < 0.01));
}

#[test]
fn tracks_arcs_and_vias() {
    let d = board(
        r#"(segment (start 0 0) (end 10 0) (width 1) (layer "F.Cu"))
           (segment (start 0 5) (end 10 5) (width 1) (layer "B.Cu"))
           (arc (start 20 0) (mid 25 5) (end 30 0) (width 0.6) (layer "F.Cu"))
           (via (at 5 10) (size 2) (drill 1) (layers "F.Cu" "B.Cu"))"#,
    );
    Look::at(&d, &["F.Cu"]).check(&[[0.0, 0.4], [10.4, 0.0], [25.0, 5.2]], &[[0.0, 0.6], [10.6, 0.0], [5.0, 5.0], [25.0, 4.0], [25.0, -5.0]]);
    Look::at(&d, &["B.Cu"]).check(&[[5.0, 5.0]], &[[5.0, 0.0]]);
    let v = Look::at(&d, &["Vias"]);
    v.check(&[[5.8, 10.0]], &[[6.2, 10.0]]);
    let both = Look::at(&d, &["Vias", "Holes"]);
    assert_ne!(both.color(5.0, 10.0), v.color(5.8, 10.0));
    assert!(d.summary.contains("1 via"));
}

#[test]
fn pads_follow_their_footprint() {
    // The angle of a pad in a board already contains the one of its footprint.
    let d = board(
        r#"(footprint "a" (layer "F.Cu") (at 100 50 90)
             (pad "1" smd rect (at 10 0 90) (size 4 1) (layers "F.Cu"))
             (pad "2" smd oval (at -10 0 90) (size 4 1) (layers "F.Cu"))
             (pad "3" thru_hole circle (at 0 5 90) (size 2 2) (drill 1) (layers "*.Cu"))
             (fp_line (start 0 0) (end 5 0) (stroke (width 0.5) (type solid)) (layer "F.SilkS")))"#,
    );
    let copper = Look::at(&d, &["F.Cu"]);
    // Turned counterclockwise on the screen: +x becomes up.
    copper.check(&[[100.0, 40.0], [100.45, 41.95]], &[[101.5, 40.0], [102.0, 40.0], [110.0, 50.0]]);
    copper.check(&[[100.0, 60.0], [100.0, 61.9]], &[[100.45, 61.95]]); // round ends
    Look::at(&d, &["Through-hole pads"]).check(&[[105.8, 50.0]], &[[100.0, 55.0]]);
    Look::at(&d, &["F.Silkscreen"]).check(&[[100.0, 47.0]], &[[103.0, 50.0]]);
}

#[test]
fn pad_shapes() {
    let pad = |shape: &str| board(&format!(r#"(footprint "a" (layer "F.Cu") (at 0 0) (pad "1" smd {shape} (layers "F.Cu")))"#));
    let look = |shape: &str, inside: &[[f64; 2]], outside: &[[f64; 2]]| Look::at(&pad(shape), &["F.Cu"]).check(inside, outside);
    look("circle (at 0 0) (size 4 4)", &[[1.9, 0.0], [1.3, 1.3]], &[[1.6, 1.6]]);
    look("roundrect (at 0 0) (size 4 2) (roundrect_rratio 0.5)", &[[1.9, 0.0], [0.0, 0.9]], &[[1.9, 0.9]]);
    look("roundrect (at 0 0) (size 4 4) (roundrect_rratio 0) (chamfer_ratio 0.25) (chamfer top_left)", &[[1.9, -1.9], [-1.0, -1.0]], &[[-1.8, -1.8]]);
    look("rect (at 0 0 45) (size 4 1)", &[[1.0, -1.0]], &[[1.0, 1.0]]);
    look("rect (at 0 0) (size 2 2) (drill (offset 5 0))", &[[5.0, 0.0]], &[[0.0, 0.0]]);
    look(
        "custom (at 10 0 90) (size 1 1) (options (clearance outline) (anchor rect)) (primitives (gr_poly (pts (xy 0 0) (xy 6 0) (xy 6 1) (xy 0 1)) (width 0) (fill yes)))",
        &[[10.0, 0.0], [10.5, -5.0]],
        &[[15.0, 0.5], [9.0, -5.0]],
    );
    look("trapezoid (at 0 0) (size 4 4) (rect_delta 0 2)", &[[0.0, 1.9], [0.0, -1.9]], &[]);
}

#[test]
fn the_back() {
    let d = board(
        r#"(footprint "a" (layer "B.Cu") (at 0 0 180)
             (pad "1" smd rect (at 5 0 180) (size 2 1) (layers "B.Cu" "B.Paste")))
           (gr_line (start 20 0) (end 30 0) (stroke (width 1) (type solid)) (layer "B.SilkS"))
           (gr_line (start 20 10) (end 30 10) (stroke (width 1) (type solid)) (layer "F.SilkS"))
           (segment (start 20 20) (end 30 20) (width 1) (layer "F.Cu")) (segment (start 25 15) (end 25 25) (width 1) (layer "B.Cu"))"#,
    );
    assert!(d.scene.two_sided);
    Look::at(&d, &["B.Cu"]).check(&[[-5.0, 0.0]], &[[5.0, 0.0]]);
    // The side that one looks at is on top.
    let layers = ["F.Cu", "B.Cu"];
    let front = Look::at(&d, &layers);
    let back = Look::at(&d, &layers).behind();
    assert_ne!(front.color(25.0, 20.0), back.color(25.0, 20.0));
    back.check(&[[-5.0, 0.0], [21.0, 20.0]], &[[5.0, 0.0]]);
}

#[test]
fn zones_and_edges() {
    let d = board(
        r#"(zone (net 1) (layer "F.Cu") (polygon (pts (xy 0 0) (xy 20 0) (xy 20 20) (xy 0 20)))
             (filled_polygon (layer "F.Cu") (pts (xy 1 1) (xy 19 1) (xy 19 19) (xy 1 19) (xy 1 1) (xy 5 5) (xy 5 10) (xy 10 10) (xy 10 5) (xy 5 5))))
           (gr_rect (start 0 0) (end 20 20) (stroke (width 0.1) (type default)) (fill none) (layer "Edge.Cuts"))
           (gr_circle (center 15 15) (end 17 15) (stroke (width 0.1) (type default)) (fill none) (layer "Edge.Cuts"))"#,
    );
    Look::at(&d, &["F.Cu"]).check(&[[2.0, 2.0], [15.0, 3.0]], &[[0.5, 0.5], [7.0, 7.0]]);
    Look::at(&d, &["Board"]).check(&[[0.5, 0.5], [7.0, 7.0]], &[[15.0, 15.0], [21.0, 5.0]]);
    assert!(d.summary.starts_with("20 × 20 mm"), "{}", d.summary);
}

#[test]
fn old_files() {
    let d = draw(
        r#"(kicad_pcb (version 20171130) (host pcbnew 5.0) (layers (0 F.Cu signal) (31 B.Cu signal) (37 F.SilkS user) (44 Edge.Cuts user))
           (module a (layer F.Cu) (at 10 10) (fp_line (start -2 0) (end 2 0) (layer F.SilkS) (width 0.4)) (pad 1 smd rect (at 0 3) (size 2 1) (layers F.Cu)))
           (gr_arc (start 30 10) (end 35 10) (angle 90) (layer F.SilkS) (width 0.4)))"#,
    );
    Look::at(&d, &["F.Cu"]).check(&[[10.0, 13.0]], &[[10.0, 10.0]]);
    // The center, the first point, and the angle, clockwise on the screen.
    let h = 5.0 * 0.5f64.sqrt();
    Look::at(&d, &["F.SilkS"]).check(&[[11.9, 10.0], [30.0 + h, 10.0 + h], [30.0, 15.0]], &[[30.0 + h, 10.0 - h], [30.0, 10.0]]);
}

fn schematic(items: &str) -> circuit_core::document::Drawing {
    draw(&format!(
        r#"(kicad_sch (version 20231120) (generator "test") (paper "A4")
        (lib_symbols (symbol "L:X" (symbol "X_1_1"
            (rectangle (start 5 2) (end 9 -2) (stroke (width 0.4) (type default)) (fill (type none)))
            (polyline (pts (xy 0 0) (xy 0 6)) (stroke (width 0.4) (type default)) (fill (type none))))
          (symbol "X_2_1" (polyline (pts (xy -8 0) (xy -4 0)) (stroke (width 0.4) (type default)) (fill (type none))))))
        {items})"#
    ))
}

#[test]
fn symbols_turn_and_mirror() {
    // The library has y up. Each case has where the line to (0, 6) and the box at (5..9, 0) go.
    let cases: [(&str, [f64; 2], [f64; 2]); 6] = [
        ("(at 100 100 0)", [0.0, -5.0], [9.0, 0.0]),
        ("(at 100 100 90)", [-5.0, 0.0], [0.0, -9.0]),
        ("(at 100 100 180)", [0.0, 5.0], [-9.0, 0.0]),
        ("(at 100 100 270)", [5.0, 0.0], [0.0, 9.0]),
        ("(at 100 100 0) (mirror x)", [0.0, 5.0], [9.0, 0.0]),
        ("(at 100 100 0) (mirror y)", [0.0, -5.0], [-9.0, 0.0]),
    ];
    for (place, line, side) in cases {
        let d = schematic(&format!(r#"(symbol (lib_id "L:X") {place} (unit 1))"#));
        let look = Look::at(&d, &["Symbols"]);
        assert!(look.hit(100.0 + line[0], 100.0 + line[1]), "{place}: line");
        assert!(look.hit(100.0 + side[0], 100.0 + side[1]), "{place}: box");
        assert!(!look.hit(100.0 - line[0], 100.0 - line[1]) && !look.hit(100.0 - side[0], 100.0 - side[1]), "{place}: other side");
    }
    let d = schematic(r#"(symbol (lib_id "L:X") (at 100 100 0) (unit 2))"#);
    Look::at(&d, &["Symbols"]).check(&[[94.0, 100.0]], &[[100.0, 95.0], [109.0, 100.0]]);
}

#[test]
fn schematics() {
    let d = schematic(
        r#"(wire (pts (xy 10 50) (xy 40 50)) (stroke (width 0) (type default)))
           (junction (at 20 50) (diameter 0)) (no_connect (at 60 60))
           (sheet (at 100 20) (size 30 20) (stroke (width 0.2) (type solid)) (fill (color 0 0 0 0))
             (property "Sheetname" "S" (at 100 19 0)) (property "Sheetfile" "s.kicad_sch" (at 100 41 0)))"#,
    );
    let wires = Look::at(&d, &["Wires and buses"]);
    wires.check(&[[15.0, 50.0], [20.0, 50.3]], &[[45.0, 50.0], [25.0, 50.3]]);
    Look::at(&d, &["Sheets"]).check(&[[100.0, 30.0], [130.0, 30.0]], &[[90.0, 30.0]]);
    assert_eq!(d.note, "The sheets are in files of their own.");
}

#[test]
fn libraries() {
    let data = sample("symbols.kicad_sym");
    let document = Document::parse(data.clone(), "symbols.kicad_sym", &|| false).unwrap();
    assert!(document.items.len() > 5);
    for (i, item) in document.items.iter().enumerate() {
        let d = draw_item(&data, i).unwrap();
        assert!(d.summary.starts_with(&item.name), "{}", d.summary);
        assert!(!d.scene.segments.is_empty());
    }
    // A symbol that extends another one has its lines.
    let d = draw(
        r#"(kicad_symbol_lib (version 20231120) (symbol "B" (extends "A") (property "Value" "B" (at 0 9 0)))
             (symbol "A" (property "Value" "A" (at 0 9 0)) (symbol "A_0_1" (circle (center 3 4) (radius 1) (stroke (width 0.2) (type default)) (fill (type none))))))"#,
    );
    Look::all(&d).check(&[[4.0, -4.0]], &[[3.0, 4.0]]);
}

#[test]
fn samples_in_both_languages() {
    for name in SAMPLES {
        let document = Document::parse(sample(name), name, &|| false).unwrap();
        let english = document.draw(0, Lang::English, None, None, &|| false).unwrap();
        let turkish = document.draw(0, Lang::Turkish, None, None, &|| false).unwrap();
        assert_ne!(english.summary, turkish.summary, "{name}");
        if name.ends_with("pcb") {
            assert_eq!(english.scene.segments.len(), turkish.scene.segments.len());
        }
        let s = &english.scene;
        // Every element belongs to one batch, and every batch to a layer.
        assert_eq!(s.batches.iter().map(|b| b.segments.len()).sum::<usize>(), s.segments.len());
        assert_eq!(s.batches.iter().map(|b| b.vertices.len()).sum::<usize>(), s.vertices.len());
        assert!(s.batches.iter().all(|b| b.layer < s.layers.len() && b.vertices.len() % 3 == 0));
    }
}

#[test]
fn zones_in_footprints() {
    // Their points are places on the board, unlike everything else in a footprint.
    let d = board(
        r#"(footprint "a" (layer "F.Cu") (at 100 50 90) (pad "1" smd rect (at 0 0 90) (size 1 1) (layers "F.Cu"))
             (zone (net 1) (layer "F.Cu") (polygon (pts (xy 90 60) (xy 96 60) (xy 96 64) (xy 90 64)))
               (filled_polygon (layer "F.Cu") (pts (xy 90 60) (xy 96 60) (xy 96 64) (xy 90 64)))))"#,
    );
    Look::at(&d, &["F.Cu"]).check(&[[93.0, 62.0], [100.0, 50.0]], &[[162.0, -43.0], [97.0, 62.0]]);
}

#[test]
fn letters_left_free() {
    let text = |layer: &str| board(&format!(r#"(gr_text "I" (at 50 50) (layer {layer}) (effects (font (size 4 4) (thickness 0.6))))"#));
    let d = text(r#""F.SilkS" knockout"#);
    assert!(d.scene.layers.iter().all(|l| l.name != "knockout"));
    let look = Look::at(&d, &["F.Silkscreen"]);
    look.check(&[[50.0, 53.0], [51.5, 50.0]], &[[50.0, 57.0], [58.0, 50.0]]);
    assert_ne!(look.color(50.0, 50.0), look.color(51.5, 50.0));
    Look::at(&text(r#""F.SilkS""#), &["F.Silkscreen"]).check(&[[50.0, 50.0]], &[[51.5, 50.0]]);
}

#[test]
fn layers_named_twice() {
    let d = board(r#"(footprint "a" (layer "F.Cu") (at 0 0) (pad "" smd rect (at 0 0) (size 1 1) (layers "*.Cu" "F.Cu" "*.Cu")))"#);
    assert_eq!(d.scene.vertices.len(), 2 * 6);
}

#[test]
fn marks_before_names() {
    let count = |text: &str| {
        let d = board(&format!(r#"(gr_text {text} (at 0 0) (layer "F.SilkS")) (footprint "a" (layer "F.Cu") (at 9 9) (fp_text {text} (at 0 0) (layer "F.SilkS")))"#));
        d.scene.segments.len()
    };
    assert!(count(r#"locked "user" "HE""#) > 0);
    let field = |mark: &str| {
        let d = schematic(&format!(r#"(symbol (lib_id "L:X") (at 100 100 0) (property {mark} "A" "HHH" (at 150 100 0)))"#));
        let names = Look::at(&d, &["References and values"]);
        (0..60).filter(|i| names.hit(147.0 + *i as f64 * 0.1, 100.3)).count()
    };
    assert!(field("") > 0);
    assert_eq!(field("private"), field(""));
}

#[test]
fn joined_cells() {
    let d = board(
        r#"(table (cells (table_cell "A" (start 0 0) (end 20 10) (span 2 1) (layer "F.SilkS")) (table_cell "HIDDEN" (start 10 0) (end 20 10) (span 0 0) (layer "F.SilkS"))))"#,
    );
    let one = board(r#"(gr_text_box "A" (start 0 0) (end 20 10) (layer "F.SilkS"))"#);
    assert_eq!(d.scene.segments.len(), one.scene.segments.len());
}

#[test]
fn other_names_of_pins() {
    let pin = |chosen: &str| {
        draw(&format!(
            r#"(kicad_sch (lib_symbols (symbol "L:P" (symbol "P_1_1" (pin input line (at 0 0 0) (length 2) (name "I") (number "3")
                 (alternate "LONG_NAME" output line))))) (symbol (lib_id "L:P") (at 50 50 0) (pin "3" {chosen})))"#
        ))
        .scene
        .segments
        .len()
    };
    assert!(pin(r#"(alternate "LONG_NAME")"#) > pin("") + 10);
}

#[test]
fn not_fitted() {
    // The cross is over the symbol, also if its position is at one end.
    let d = schematic(r#"(symbol (lib_id "L:X") (at 100 100 0) (dnp yes))"#);
    let cross = |p: [f64; 2]| Look::at(&d, &["Symbols"]).color(p[0], p[1]);
    let plain = schematic(r#"(symbol (lib_id "L:X") (at 100 100 0))"#);
    // The symbol goes from (99.8, 93.8) to (109.2, 102.2).
    assert_ne!(cross([104.5, 98.0]), Look::at(&plain, &["Symbols"]).color(104.5, 98.0));
}

#[test]
fn far_from_the_page() {
    let size = |x: f64| schematic(&format!(r#"(wire (pts (xy 10 10) (xy {x} 10)))"#)).scene.bounds.size()[0];
    assert!((size(200.0) - 297.0).abs() < 0.1);
    assert!((size(400.0) - 400.0).abs() < 1.0);
    assert!((size(1200.0) - 297.0).abs() < 0.1);
}

#[test]
fn narrow_areas_far_away() {
    // Much less than a pixel wide, but they may not break up.
    let d = board(
        r#"(gr_poly (pts (xy 0 0) (xy 300 100) (xy 300 100.05) (xy 0 0.05)) (fill solid) (width 0) (layer "F.Cu"))
           (footprint "a" (layer "F.Cu") (at 0 0) (pad "" smd rect (at 150 150 0) (size 280 0.05) (layers "F.Cu")))
           (gr_rect (start 0 0) (end 300 200) (layer "Edge.Cuts") (width 0.1))"#,
    );
    let mut camera = Camera::default();
    camera.set_view(300.0, 200.0, [0.0; 4]);
    camera.set_bounds(d.scene.bounds);
    let paint = |visible: &[bool]| {
        let options = circuit_core::raster::Options { dark: false, visible, pixels: 1.0, thinnest: 1.0 };
        circuit_core::raster::render(&d.scene, &camera, 300, 200, &options)
    };
    let none = paint(&vec![false; d.scene.layers.len()]);
    let copper = paint(&d.scene.layers.iter().map(|l| l.name == "F.Cu").collect::<Vec<_>>());
    let differs = |x: usize, rows: std::ops::Range<usize>| rows.into_iter().any(|y| copper[(y * 300 + x) * 4 + 1] as u32 + 90 < none[(y * 300 + x) * 4 + 1] as u32);
    for x in 30..270 {
        assert!(differs(x, 0..120), "the polygon breaks up at {x}");
        assert!(differs(x, 130..170), "the pad breaks up at {x}");
    }
}

#[test]
fn own_colors_stay_apart() {
    // These two once counted as the same.
    let d = schematic(
        r#"(rectangle (start 10 10) (end 20 20) (stroke (width -1)) (fill (type color) (color 130 0 0 1)))
           (rectangle (start 30 10) (end 40 20) (stroke (width -1)) (fill (type color) (color 0 70 0 1)))"#,
    );
    let look = Look::at(&d, &["Text and graphics"]);
    let (a, b) = (look.color(15.0, 15.0), look.color(35.0, 15.0));
    assert!(a[0] > 100 && a[1] < 20 && b[0] < 20 && b[1] > 50, "{a:?} {b:?}");
}

#[test]
fn footprints_are_shown_whole() {
    // It has a piece of an outline, and something on a layer that is off.
    let d = draw(
        r#"(footprint "a" (layer "F.Cu") (fp_line (start 0 0) (end 10 0) (layer "Edge.Cuts") (width 0.1))
             (pad "1" smd rect (at 5 20) (size 4 4) (layers "F.Cu")) (fp_line (start 0 0) (end 500 0) (layer "F.Mask") (width 0.1)))"#,
    );
    let b = d.scene.bounds;
    assert!(b.max[1] >= 22.0 && b.max[0] < 20.0, "{b:?}");
}
