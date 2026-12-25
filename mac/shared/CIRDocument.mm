#import "CIRDocument.h"

#import <CoreText/CoreText.h>
#import <ImageIO/ImageIO.h>

#import "CIRText.h"

#include <cmath>
#include <vector>

BOOL CIRTurkish(void) {
    static BOOL turkish;
    static dispatch_once_t once;
    dispatch_once(&once, ^{ turkish = [NSLocale.preferredLanguages.firstObject hasPrefix:@"tr"]; });
    return turkish;
}

namespace {

// Collects the outline of a character as points.
struct Outline {
    float *points;
    size_t capacity, count = 0;
    double scale;
    CGPoint last = CGPointZero;
    bool open = false;
    void add(CGPoint p) {
        // Two places are always left for the end of the contour.
        if (count + 4 <= capacity) {
            points[count++] = (float)(p.x * scale);
            points[count++] = (float)(p.y * scale);
        }
        last = p;
        open = true;
    }
    void end() {
        if (open && count + 2 <= capacity) {
            points[count++] = NAN;
            points[count++] = NAN;
        }
        open = false;
    }
};

void addElement(void *info, const CGPathElement *e) {
    Outline &o = *static_cast<Outline *>(info);
    const CGPoint a = o.last, *p = e->points;
    constexpr int steps = 8;
    switch (e->type) {
        case kCGPathElementMoveToPoint:
            o.end();
            o.add(p[0]);
            break;
        case kCGPathElementAddLineToPoint: o.add(p[0]); break;
        case kCGPathElementAddQuadCurveToPoint:
            for (int i = 1; i <= steps; ++i) {
                double t = i / (double)steps, s = 1 - t;
                o.add(CGPointMake(s * s * a.x + 2 * s * t * p[0].x + t * t * p[1].x, s * s * a.y + 2 * s * t * p[0].y + t * t * p[1].y));
            }
            break;
        case kCGPathElementAddCurveToPoint:
            for (int i = 1; i <= steps; ++i) {
                double t = i / (double)steps, s = 1 - t;
                double w[] = {s * s * s, 3 * s * s * t, 3 * s * t * t, t * t * t};
                o.add(CGPointMake(w[0] * a.x + w[1] * p[0].x + w[2] * p[1].x + w[3] * p[2].x, w[0] * a.y + w[1] * p[0].y + w[2] * p[1].y + w[3] * p[2].y));
            }
            break;
        case kCGPathElementCloseSubpath: o.end(); break;
    }
}

// For characters that the core has no lines for, and for texts with a font.
size_t glyph(uint32_t character, uint32_t style, float *points, size_t capacity, float *advance) {
    *advance = 0;
    @autoreleasepool {
        UTF32Char c = CFSwapInt32HostToLittle(character);
        NSString *text = [[NSString alloc] initWithBytes:&c length:4 encoding:NSUTF32LittleEndianStringEncoding];
        if (text.length == 0 || text.length > 2) return 0;
        NSString *name = style & CIRMono ? @"Menlo" : style & CIRSerif ? @"Times New Roman" : @"Helvetica";
        id made = CFBridgingRelease(CTFontCreateWithName((__bridge CFStringRef)name, 100, nullptr));
        if (style & CIRBold) {
            id bold = CFBridgingRelease(CTFontCreateCopyWithSymbolicTraits((__bridge CTFontRef)made, 100, nullptr, kCTFontBoldTrait, kCTFontBoldTrait));
            if (bold) made = bold;
        }
        id chosen = CFBridgingRelease(CTFontCreateForString((__bridge CTFontRef)made, (__bridge CFStringRef)text, CFRangeMake(0, (CFIndex)text.length)));
        CTFontRef font = (__bridge CTFontRef)chosen;
        UniChar units[2];
        [text getCharacters:units range:NSMakeRange(0, text.length)];
        CGGlyph glyphs[2] = {};
        if (!font || !CTFontGetGlyphsForCharacters(font, units, glyphs, (CFIndex)text.length) || glyphs[0] == 0) return 0;
        CGFloat height = CTFontGetCapHeight((__bridge CTFontRef)made);
        if (height <= 0) return 0;
        CGSize size;
        CTFontGetAdvancesForGlyphs(font, kCTFontOrientationHorizontal, glyphs, &size, 1);
        Outline outline{points, capacity, 0, 1 / height};
        if (id path = CFBridgingRelease(CTFontCreatePathForGlyph(font, glyphs[0], nullptr)))
            CGPathApply((__bridge CGPathRef)path, &outline, addElement);
        outline.end();
        *advance = (float)(size.width / height);
        return outline.count;
    }
}

void image(const uint8_t *bytes, size_t length, CIRDeliver deliver, void *sink) {
    @autoreleasepool {
        NSData *data = [NSData dataWithBytes:bytes length:length];
        id owned = CFBridgingRelease(CGImageSourceCreateWithData((__bridge CFDataRef)data, nullptr));
        CGImageSourceRef source = (__bridge CGImageSourceRef)owned;
        if (!source) return;
        NSDictionary *properties = CFBridgingRelease(CGImageSourceCopyPropertiesAtIndex(source, 0, nullptr));
        double w = [properties[(id)kCGImagePropertyPixelWidth] doubleValue], h = [properties[(id)kCGImagePropertyPixelHeight] doubleValue];
        // A small file can unpack to gigabytes.
        if (w * h > 200e6) return;
        double ppi = [properties[(id)kCGImagePropertyDPIWidth] doubleValue];
        NSDictionary *options = @{
            (id)kCGImageSourceCreateThumbnailFromImageAlways : @YES,
            (id)kCGImageSourceThumbnailMaxPixelSize : @2048,
        };
        id small = CFBridgingRelease(CGImageSourceCreateThumbnailAtIndex(source, 0, (__bridge CFDictionaryRef)options));
        CGImageRef picture = (__bridge CGImageRef)small;
        if (!picture || w <= 0 || h <= 0) return;
        size_t width = CGImageGetWidth(picture), height = CGImageGetHeight(picture);
        std::vector<uint8_t> pixels(width * height * 4);
        CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
        CGContextRef context = CGBitmapContextCreate(pixels.data(), width, height, 8, width * 4, space, kCGImageAlphaPremultipliedLast);
        CGColorSpaceRelease(space);
        if (!context) return;
        CGContextDrawImage(context, CGRectMake(0, 0, width, height), picture);
        CGContextRelease(context);
        for (size_t i = 0; i < pixels.size(); i += 4)
            if (uint8_t a = pixels[i + 3]; a > 0 && a < 255)
                for (int k = 0; k < 3; ++k) pixels[i + k] = (uint8_t)MIN(255, pixels[i + k] * 255 / a);
        deliver(sink, (uint32_t)width, (uint32_t)height, pixels.data(), w, h, ppi);
    }
}

bool stop(void *context) { return ((__bridge BOOL (^)(void))context)(); }

NSError *problem(CIRStatus status, const char *text) {
    if (status == CIRCancelled) return [NSError errorWithDomain:NSCocoaErrorDomain code:NSUserCancelledError userInfo:nil];
    return [NSError errorWithDomain:NSCocoaErrorDomain
                               code:NSFileReadCorruptFileError
                           userInfo:@{NSLocalizedDescriptionKey : @(text) ?: @""}];
}

}  // namespace

@implementation CIRLoadedDrawing {
    CIRDrawing *_handle;
}
- (instancetype)initWithHandle:(CIRDrawing *)handle {
    if ((self = [super init])) {
        _handle = handle;
        circuit_drawing_view(handle, &_view);
        _summary = @(_view.summary) ?: @"";
        _note = @(_view.note) ?: @"";
    }
    return self;
}
- (const CIRDrawing *)handle { return _handle; }
- (void)dealloc { circuit_drawing_free(_handle); }
@end

@implementation CIRLoadedDocument {
    CIRDocument *_handle;
}

+ (instancetype)documentWithContentsOfURL:(NSURL *)url cancelled:(BOOL (^)(void))cancelled error:(NSError **)error {
    CIRDocument *handle = nullptr;
    char text[512] = "";
    CIRStatus status = circuit_open(url.fileSystemRepresentation, CIRTurkish(), stop, (__bridge void *)cancelled, &handle, text, sizeof text);
    if (status != CIRDone) {
        if (error) *error = problem(status, text);
        return nil;
    }
    CIRLoadedDocument *document = [[self alloc] init];
    document->_handle = handle;
    return document;
}
- (void)dealloc { circuit_document_free(_handle); }
- (CIRKind)kind { return circuit_document_kind(_handle); }
- (NSUInteger)itemCount { return circuit_item_count(_handle); }
- (NSString *)nameOfItem:(NSUInteger)index { return @(circuit_item_name(_handle, index)) ?: @""; }
- (NSString *)descriptionOfItem:(NSUInteger)index { return @(circuit_item_description(_handle, index)) ?: @""; }

- (CIRLoadedDrawing *)drawItem:(NSUInteger)index cancelled:(BOOL (^)(void))cancelled error:(NSError **)error {
    CIRDrawing *drawing = nullptr;
    char text[512] = "";
    CIRStatus status = circuit_draw(_handle, index, CIRTurkish(), glyph, image, stop, (__bridge void *)cancelled, &drawing, text, sizeof text);
    if (status != CIRDone) {
        if (error) *error = problem(status, text);
        return nil;
    }
    return [[CIRLoadedDrawing alloc] initWithHandle:drawing];
}

@end

CGImageRef CIRNewImage(CIRLoadedDrawing *drawing, const CIRCamera *camera, uint32_t width, uint32_t height, double pixelsPerPoint, BOOL dark,
                       const bool *visible) {
    NSMutableData *pixels = [NSMutableData dataWithLength:(NSUInteger)width * height * 4];
    if (!circuit_render(drawing.handle, camera, width, height, pixelsPerPoint, pixelsPerPoint, dark, visible, (uint8_t *)pixels.mutableBytes, pixels.length))
        return nil;
    CGDataProviderRef provider = CGDataProviderCreateWithCFData((__bridge CFDataRef)pixels);
    CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGImageRef image = CGImageCreate(width, height, 8, 32, width * 4, space, (CGBitmapInfo)kCGImageAlphaNoneSkipLast, provider, nullptr, true,
                                     kCGRenderingIntentDefault);
    CGColorSpaceRelease(space);
    CGDataProviderRelease(provider);
    return image;
}
