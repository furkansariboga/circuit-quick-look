//! The C interface, see include/circuit_core.h. The only place with unsafe code.
use crate::camera::Camera;
use crate::common::Decoded;
use crate::document::{Document, Drawing, Kind};
use crate::error::{Error, Lang};
use crate::raster::{render, Options};
use crate::scene::{Segment, Vertex};
use crate::text::Outline;
use std::ffi::{c_char, c_void, CStr, CString, OsStr};
use std::os::unix::ffi::OsStrExt;
use std::panic::{catch_unwind, AssertUnwindSafe};

pub struct CIRDocument {
    document: Document,
    items: Vec<(CString, CString)>,
}

pub struct CIRDrawing {
    drawing: Drawing,
    names: Vec<CString>,
    summary: CString,
    note: CString,
    batches: Vec<CBatch>,
    front: Vec<u32>,
    back: Vec<u32>,
}

type Cancelled = Option<extern "C" fn(*mut c_void) -> bool>;
type GlyphSource = Option<extern "C" fn(u32, u32, *mut f32, usize, *mut f32) -> usize>;
type Deliver = extern "C" fn(*mut c_void, u32, u32, *const u8, f64, f64, f64);
type ImageSource = Option<extern "C" fn(*const u8, usize, Deliver, *mut c_void)>;

/// The caller promises that `cancelled` can be called on any thread.
struct Stop(Cancelled, *mut c_void);
unsafe impl Sync for Stop {}
impl Stop {
    fn now(&self) -> bool {
        self.0.is_some_and(|f| f(self.1))
    }
}

fn lang(turkish: bool) -> Lang {
    if turkish {
        Lang::Turkish
    } else {
        Lang::English
    }
}

fn c_string(text: &str) -> CString {
    CString::new(text.replace('\0', "")).unwrap_or_default()
}

/// 0: done, 1: failed, 2: cancelled.
unsafe fn report<T>(result: std::thread::Result<Result<T, Error>>, turkish: bool, out: *mut *mut T, error: *mut c_char, size: usize) -> i32 {
    let problem = match result {
        Ok(Ok(value)) => {
            *out = Box::into_raw(Box::new(value));
            return 0;
        }
        Ok(Err(e)) => e,
        Err(_) => Error::Damaged(0),
    };
    *out = std::ptr::null_mut();
    let text = if problem == Error::Damaged(0) {
        lang(turkish).pick("The file is damaged.", "Dosya hasarlı.").to_string()
    } else {
        problem.message(lang(turkish))
    };
    if !error.is_null() && size > 0 {
        // Not in the middle of a character.
        let mut n = text.len().min(size - 1);
        while !text.is_char_boundary(n) {
            n -= 1;
        }
        std::ptr::copy_nonoverlapping(text.as_ptr(), error.cast(), n);
        *error.add(n) = 0;
    }
    if problem == Error::Cancelled {
        2
    } else {
        1
    }
}

/// # Safety
/// The pointers must be valid, as the header says. This holds for all functions here.
#[no_mangle]
pub unsafe extern "C" fn circuit_open(
    path: *const c_char,
    turkish: bool,
    cancelled: Cancelled,
    context: *mut c_void,
    out: *mut *mut CIRDocument,
    error: *mut c_char,
    size: usize,
) -> i32 {
    let stop = Stop(cancelled, context);
    let path = std::path::Path::new(OsStr::from_bytes(CStr::from_ptr(path).to_bytes()));
    let result = catch_unwind(AssertUnwindSafe(|| {
        let document = Document::open(path, &|| stop.now())?;
        let items = document.items.iter().map(|i| (c_string(&i.name), c_string(&i.description))).collect();
        Ok(CIRDocument { document, items })
    }));
    report(result, turkish, out, error, size)
}

/// # Safety
/// See above.
#[no_mangle]
pub unsafe extern "C" fn circuit_document_free(document: *mut CIRDocument) {
    if !document.is_null() {
        drop(Box::from_raw(document));
    }
}

/// # Safety
/// See above.
#[no_mangle]
pub unsafe extern "C" fn circuit_document_kind(document: *const CIRDocument) -> i32 {
    match (*document).document.kind {
        Kind::Board => 0,
        Kind::Schematic => 1,
        Kind::Footprint => 2,
        Kind::Library => 3,
    }
}

/// # Safety
/// See above.
#[no_mangle]
pub unsafe extern "C" fn circuit_item_count(document: *const CIRDocument) -> usize {
    let document = &*document;
    document.items.len()
}

/// # Safety
/// See above.
#[no_mangle]
pub unsafe extern "C" fn circuit_item_name(document: *const CIRDocument, index: usize) -> *const c_char {
    let document = &*document;
    document.items.get(index).map_or(c"".as_ptr(), |i| i.0.as_ptr())
}

/// # Safety
/// See above.
#[no_mangle]
pub unsafe extern "C" fn circuit_item_description(document: *const CIRDocument, index: usize) -> *const c_char {
    let document = &*document;
    document.items.get(index).map_or(c"".as_ptr(), |i| i.1.as_ptr())
}

extern "C" fn deliver(sink: *mut c_void, width: u32, height: u32, pixels: *const u8, w: f64, h: f64, ppi: f64) {
    if sink.is_null() || pixels.is_null() || width == 0 || height == 0 || width > 16384 || height > 16384 {
        return;
    }
    let count = width as usize * height as usize * 4;
    // The sink is the variable in `circuit_draw` below, during the call.
    unsafe {
        let pixels = std::slice::from_raw_parts(pixels, count).to_vec();
        *sink.cast::<Option<Decoded>>() = Some(Decoded { width, height, pixels, original: [w, h], ppi });
    }
}

/// # Safety
/// See above.
#[no_mangle]
pub unsafe extern "C" fn circuit_draw(
    document: *const CIRDocument,
    index: usize,
    turkish: bool,
    glyphs: GlyphSource,
    images: ImageSource,
    cancelled: Cancelled,
    context: *mut c_void,
    out: *mut *mut CIRDrawing,
    error: *mut c_char,
    size: usize,
) -> i32 {
    let stop = Stop(cancelled, context);
    let stop = &stop;
    let document = &(*document).document;
    let glyph = |c: char, style: u32| {
        let mut points = vec![0f32; 8192];
        let mut advance = 0f32;
        let n = glyphs?(c as u32, style, points.as_mut_ptr(), points.len(), &mut advance).min(points.len());
        if advance.is_nan() || advance <= 0.0 {
            return None;
        }
        let mut contours = vec![Vec::new()];
        for p in points[..n].chunks_exact(2) {
            if p[0].is_nan() {
                contours.push(Vec::new());
            } else {
                contours.last_mut().unwrap().push([p[0] as f64, p[1] as f64]);
            }
        }
        contours.retain(|c| c.len() > 2);
        Some(Outline { contours, advance: advance as f64 })
    };
    let image = |bytes: &[u8]| {
        let mut result: Option<Decoded> = None;
        images?(bytes.as_ptr(), bytes.len(), deliver, (&mut result as *mut Option<Decoded>).cast());
        result
    };
    let result = catch_unwind(AssertUnwindSafe(|| {
        let drawing = document.draw(
            index,
            lang(turkish),
            glyphs.is_some().then_some(&glyph as _),
            images.is_some().then_some(&image as _),
            &|| stop.now(),
        )?;
        let s = &drawing.scene;
        let order = |back| s.order(back).into_iter().map(|i| i as u32).collect();
        let batches = s
            .batches
            .iter()
            .map(|b| CBatch {
                layer: b.layer,
                light: b.light,
                dark: b.dark,
                first_segment: b.segments.start,
                segments: b.segments.len(),
                first_vertex: b.vertices.start,
                vertices: b.vertices.len(),
                picture: b.image.map_or(-1, |i| i as isize),
            })
            .collect();
        Ok(CIRDrawing {
            names: s.layers.iter().map(|l| c_string(&l.name)).collect(),
            summary: c_string(&drawing.summary),
            note: c_string(&drawing.note),
            batches,
            front: order(false),
            back: if s.two_sided { order(true) } else { Vec::new() },
            drawing,
        })
    }));
    report(result, turkish, out, error, size)
}

/// # Safety
/// See above.
#[no_mangle]
pub unsafe extern "C" fn circuit_drawing_free(drawing: *mut CIRDrawing) {
    if !drawing.is_null() {
        drop(Box::from_raw(drawing));
    }
}

#[repr(C)]
pub struct CBatch {
    layer: usize,
    light: [u8; 4],
    dark: [u8; 4],
    first_segment: usize,
    segments: usize,
    first_vertex: usize,
    vertices: usize,
    picture: isize,
}

#[repr(C)]
pub struct CLayer {
    name: *const c_char,
    light: [u8; 4],
    dark: [u8; 4],
    views: u8,
    visible: bool,
    listed: bool,
}

#[repr(C)]
pub struct CPicture {
    width: u32,
    height: u32,
    pixels: *const u8,
    min: [f32; 2],
    max: [f32; 2],
}

#[repr(C)]
pub struct CView {
    segments: *const Segment,
    segment_count: usize,
    vertices: *const Vertex,
    vertex_count: usize,
    batches: *const CBatch,
    batch_count: usize,
    front: *const u32,
    front_count: usize,
    back: *const u32,
    back_count: usize,
    layer_count: usize,
    picture_count: usize,
    origin: [f64; 2],
    light: [u8; 4],
    dark: [u8; 4],
    summary: *const c_char,
    note: *const c_char,
    two_sided: bool,
}

/// The width divided by the height.
/// # Safety
/// See above.
#[no_mangle]
pub unsafe extern "C" fn circuit_drawing_shape(drawing: *const CIRDrawing) -> f64 {
    let size = (*drawing).drawing.scene.bounds.size();
    (size[0].max(0.01) / size[1].max(0.01)).clamp(0.01, 100.0)
}

/// # Safety
/// See above.
#[no_mangle]
pub unsafe extern "C" fn circuit_drawing_view(drawing: *const CIRDrawing, view: *mut CView) {
    let d = &*drawing;
    let s = &d.drawing.scene;
    *view = CView {
        segments: s.segments.as_ptr(),
        segment_count: s.segments.len(),
        vertices: s.vertices.as_ptr(),
        vertex_count: s.vertices.len(),
        batches: d.batches.as_ptr(),
        batch_count: d.batches.len(),
        front: d.front.as_ptr(),
        front_count: d.front.len(),
        back: d.back.as_ptr(),
        back_count: d.back.len(),
        layer_count: s.layers.len(),
        picture_count: s.pictures.len(),
        origin: s.origin,
        light: s.background.0,
        dark: s.background.1,
        summary: d.summary.as_ptr(),
        note: d.note.as_ptr(),
        two_sided: s.two_sided,
    };
}

/// # Safety
/// See above.
#[no_mangle]
pub unsafe extern "C" fn circuit_drawing_layer(drawing: *const CIRDrawing, index: usize, layer: *mut CLayer) -> bool {
    let d = &*drawing;
    let Some(l) = d.drawing.scene.layers.get(index) else { return false };
    *layer = CLayer { name: d.names[index].as_ptr(), light: l.light, dark: l.dark, views: l.views, visible: l.visible, listed: l.listed };
    true
}

/// # Safety
/// See above.
#[no_mangle]
pub unsafe extern "C" fn circuit_drawing_picture(drawing: *const CIRDrawing, index: usize, picture: *mut CPicture) -> bool {
    let drawing = &*drawing;
    let Some(p) = drawing.drawing.scene.pictures.get(index) else { return false };
    *picture = CPicture { width: p.width, height: p.height, pixels: p.pixels.as_ptr(), min: p.min, max: p.max };
    true
}

/// # Safety
/// See above.
#[no_mangle]
pub unsafe extern "C" fn circuit_render(
    drawing: *const CIRDrawing,
    camera: *const Camera,
    width: u32,
    height: u32,
    pixels_per_point: f64,
    thinnest: f64,
    dark: bool,
    visible: *const bool,
    out: *mut u8,
    size: usize,
) -> bool {
    let scene = &(*drawing).drawing.scene;
    if width == 0 || height == 0 || width > 8192 || height > 8192 || size != width as usize * height as usize * 4 {
        return false;
    }
    let visible: Vec<bool> = if visible.is_null() {
        scene.layers.iter().map(|l| l.visible).collect()
    } else {
        std::slice::from_raw_parts(visible, scene.layers.len()).to_vec()
    };
    let options = Options { dark, visible: &visible, pixels: pixels_per_point, thinnest };
    match catch_unwind(AssertUnwindSafe(|| render(scene, &*camera, width, height, &options))) {
        Ok(pixels) if pixels.len() == size => {
            std::ptr::copy_nonoverlapping(pixels.as_ptr(), out, size);
            true
        }
        _ => false,
    }
}

#[no_mangle]
pub extern "C" fn circuit_camera_new() -> *mut Camera {
    Box::into_raw(Box::default())
}

/// # Safety
/// See above.
#[no_mangle]
pub unsafe extern "C" fn circuit_camera_free(camera: *mut Camera) {
    if !camera.is_null() {
        drop(Box::from_raw(camera));
    }
}

/// # Safety
/// See above.
#[no_mangle]
pub unsafe extern "C" fn circuit_camera_set_drawing(camera: *mut Camera, drawing: *const CIRDrawing) {
    (*camera).set_bounds((*drawing).drawing.scene.bounds);
}

/// # Safety
/// See above.
#[no_mangle]
pub unsafe extern "C" fn circuit_camera_set_view(camera: *mut Camera, width: f64, height: f64, left: f64, right: f64, top: f64, bottom: f64) {
    (*camera).set_view(width, height, [left, right, top, bottom]);
}

/// # Safety
/// See above.
#[no_mangle]
pub unsafe extern "C" fn circuit_camera_set_mirrored(camera: *mut Camera, mirrored: bool) {
    (*camera).set_mirrored(mirrored);
}

/// # Safety
/// See above.
#[no_mangle]
pub unsafe extern "C" fn circuit_camera_fit(camera: *mut Camera) {
    (*camera).fit();
}

/// # Safety
/// See above.
#[no_mangle]
pub unsafe extern "C" fn circuit_camera_pan(camera: *mut Camera, dx: f64, dy: f64) {
    (*camera).pan(dx, dy);
}

/// # Safety
/// See above.
#[no_mangle]
pub unsafe extern "C" fn circuit_camera_zoom(camera: *mut Camera, factor: f64, x: f64, y: f64) {
    (*camera).zoom(factor, x, y);
}

#[repr(C)]
pub struct CCamera {
    center: [f64; 2],
    scale: f64,
    magnification: f64,
    mirrored: bool,
}

/// # Safety
/// See above.
#[no_mangle]
pub unsafe extern "C" fn circuit_camera_state(camera: *const Camera, state: *mut CCamera) {
    let c = &*camera;
    *state = CCamera { center: c.center, scale: c.scale, magnification: c.scale / c.fit_scale(), mirrored: c.mirrored };
}
