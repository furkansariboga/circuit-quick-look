// The C interface of the Rust core. Nothing here throws or unwinds. Lengths are in
// millimeters, y pointing down. Texts are UTF-8 and never NULL.
#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct CIRDocument CIRDocument;
typedef struct CIRDrawing CIRDrawing;
typedef struct CIRCamera CIRCamera;

typedef enum { CIRDone = 0, CIRFailed = 1, CIRCancelled = 2 } CIRStatus;
typedef enum { CIRBoard = 0, CIRSchematic = 1, CIRFootprint = 2, CIRLibrary = 3 } CIRKind;

// Can be called on any thread.
typedef bool (*CIRStop)(void *context);

// Reads a file. If it fails, `error` gets a message for the user.
CIRStatus circuit_open(const char *path, bool turkish, CIRStop stop, void *context, CIRDocument **document, char *error, size_t errorSize);
void circuit_document_free(CIRDocument *document);
CIRKind circuit_document_kind(const CIRDocument *document);
// The symbols of a library. Other files have one item.
size_t circuit_item_count(const CIRDocument *document);
const char *circuit_item_name(const CIRDocument *document, size_t index);
const char *circuit_item_description(const CIRDocument *document, size_t index);

// Writes the outline of a character: x and y of each point, capital letters being 1
// high, y pointing up, and a NaN pair after each contour. Returns how many numbers it
// wrote, at most `capacity`. An advance of 0 means that there is no such character.
enum { CIRBold = 1, CIRItalic = 2, CIRSerif = 4, CIRMono = 8 };
typedef size_t (*CIRGlyphSource)(uint32_t character, uint32_t style, float *points, size_t capacity, float *advance);

// Decodes an image file and calls `deliver` with 8 bits for each of red, green, blue
// and alpha (not multiplied), the size of the original, and its pixels per inch or 0.
typedef void (*CIRDeliver)(void *sink, uint32_t width, uint32_t height, const uint8_t *pixels, double originalWidth, double originalHeight,
                           double ppi);
typedef void (*CIRImageSource)(const uint8_t *bytes, size_t length, CIRDeliver deliver, void *sink);

// Draws an item. `glyphs`, `images` and `stop` can be NULL. The document may be freed
// before the drawing.
CIRStatus circuit_draw(const CIRDocument *document, size_t index, bool turkish, CIRGlyphSource glyphs, CIRImageSource images, CIRStop stop,
                       void *context, CIRDrawing **drawing, char *error, size_t errorSize);
void circuit_drawing_free(CIRDrawing *drawing);

typedef struct {
    float a[2], b[2];
    float radius;
    float detail;  // leave it out if this height can't be read on the screen; 0: never
} CIRSegment;

typedef struct {
    float position[2];
    float detail;
} CIRVertex;

typedef struct {
    size_t layer;
    uint8_t light[4], dark[4];
    size_t firstSegment, segmentCount;
    size_t firstVertex, vertexCount;  // triangles
    ptrdiff_t picture;                // or -1
} CIRBatch;

typedef struct {
    const char *name;
    uint8_t light[4], dark[4];
    uint8_t views;  // 1: seen from the front, 2: from the back
    bool visible;   // at first
    bool listed;    // has something on it that the user can switch off
} CIRLayer;

typedef struct {
    uint32_t width, height;
    const uint8_t *pixels;
    float min[2], max[2];
} CIRPicture;

// Borrowed from the drawing. Positions are relative to the origin. Each batch is
// painted with its own alpha, but each pixel only once.
typedef struct {
    const CIRSegment *segments;
    size_t segmentCount;
    const CIRVertex *vertices;
    size_t vertexCount;
    const CIRBatch *batches;
    size_t batchCount;
    // The batches in the order of painting, seen from the front and from the back.
    const uint32_t *front;
    size_t frontCount;
    const uint32_t *back;
    size_t backCount;
    size_t layerCount, pictureCount;
    double origin[2];
    uint8_t light[4], dark[4];  // background
    const char *summary;
    const char *note;  // what is missing; can be empty
    bool twoSided;
} CIRView;

double circuit_drawing_shape(const CIRDrawing *drawing);  // width divided by height
void circuit_drawing_view(const CIRDrawing *drawing, CIRView *view);
bool circuit_drawing_layer(const CIRDrawing *drawing, size_t index, CIRLayer *layer);
bool circuit_drawing_picture(const CIRDrawing *drawing, size_t index, CIRPicture *picture);

// Draws without a graphics card: width * height * 4 bytes of RGBA, the top row first.
// `visible` has one entry for each layer, or is NULL.
bool circuit_render(const CIRDrawing *drawing, const CIRCamera *camera, uint32_t width, uint32_t height, double pixelsPerPoint, double thinnest,
                    bool dark, const bool *visible, uint8_t *pixels, size_t size);

// Points on the screen are from the center of the view, y pointing up.
CIRCamera *circuit_camera_new(void);
void circuit_camera_free(CIRCamera *camera);
void circuit_camera_set_drawing(CIRCamera *camera, const CIRDrawing *drawing);  // and fits it
void circuit_camera_set_view(CIRCamera *camera, double width, double height, double left, double right, double top, double bottom);
void circuit_camera_set_mirrored(CIRCamera *camera, bool mirrored);
void circuit_camera_fit(CIRCamera *camera);
void circuit_camera_pan(CIRCamera *camera, double dx, double dy);
void circuit_camera_zoom(CIRCamera *camera, double factor, double x, double y);

typedef struct {
    double center[2];
    double scale;          // points per millimeter
    double magnification;  // 1 when the drawing fits
    bool mirrored;
} CIRCameraState;
void circuit_camera_state(const CIRCamera *camera, CIRCameraState *state);

#ifdef __cplusplus
}
#endif
