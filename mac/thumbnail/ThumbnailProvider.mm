#import <AppKit/AppKit.h>
#import <QuickLookThumbnailing/QuickLookThumbnailing.h>

#import "CIRDocument.h"

#include <algorithm>

// Named in Info.plist.
@interface ThumbnailProvider : QLThumbnailProvider
@end

// Finder asks for many thumbnails at once. Huge files keep their plain icon.
static const unsigned long long kMaxFileSize = 100000000;
static const NSTimeInterval kMaxSeconds = 20;

@implementation ThumbnailProvider

- (void)provideThumbnailForFileRequest:(QLFileThumbnailRequest *)request
                     completionHandler:(void (^)(QLThumbnailReply *, NSError *))handler {
    NSNumber *size = nil;
    [request.fileURL getResourceValue:&size forKey:NSURLFileSizeKey error:nil];
    if (size.unsignedLongLongValue > kMaxFileSize) {
        handler(nil, [NSError errorWithDomain:NSCocoaErrorDomain code:NSFileReadTooLargeError userInfo:nil]);
        return;
    }
    NSError *error = nil;
    NSDate *limit = [NSDate dateWithTimeIntervalSinceNow:kMaxSeconds];
    BOOL (^cancelled)(void) = ^{ return (BOOL)(limit.timeIntervalSinceNow < 0); };
    CIRLoadedDocument *document = [CIRLoadedDocument documentWithContentsOfURL:request.fileURL cancelled:cancelled error:&error];
    CIRLoadedDrawing *drawing = [document drawItem:0 cancelled:cancelled error:&error];
    // The first symbol of a library can be empty. A later one stands for it then.
    for (NSUInteger i = 1; !drawing && document.kind == CIRLibrary && i < MIN(document.itemCount, 20ul) && !cancelled(); ++i)
        drawing = [document drawItem:i cancelled:cancelled error:&error];
    if (!drawing) {
        handler(nil, error ?: [NSError errorWithDomain:NSCocoaErrorDomain code:NSFileReadUnknownError userInfo:nil]);
        return;
    }
    // The picture has the shape of the drawing, within limits.
    CIRCamera *camera = circuit_camera_new();
    circuit_camera_set_view(camera, 1000, 1000, 0, 0, 0, 0);
    circuit_camera_set_drawing(camera, drawing.handle);
    double wide = circuit_drawing_shape(drawing.handle);
    CGFloat side = MIN(request.maximumSize.width, request.maximumSize.height);
    NSSize shape = wide >= 1 ? NSMakeSize(side, side / std::min(wide, 2.0)) : NSMakeSize(side * std::max(wide, 0.5), side);
    // The lines are drawn for at least 256 points, so that small icons stay clear.
    double points = std::max(1.0, 256 / side);
    circuit_camera_set_view(camera, shape.width * points, shape.height * points, 0, 0, 0, 0);
    circuit_camera_fit(camera);
    double scale = std::max(0.25, std::min(request.scale, 1024 / side));
    uint32_t w = (uint32_t)std::max(8.0, shape.width * scale), h = (uint32_t)std::max(8.0, shape.height * scale);
    CGImageRef image = CIRNewImage(drawing, camera, w, h, scale / points, NO, nullptr);
    circuit_camera_free(camera);
    if (!image) {
        handler(nil, [NSError errorWithDomain:NSCocoaErrorDomain code:NSFileReadUnknownError userInfo:nil]);
        return;
    }
    id owned = CFBridgingRelease(image);
    handler([QLThumbnailReply replyWithContextSize:shape
                                      drawingBlock:^BOOL(CGContextRef context) {
                                          // The context is in pixels, not in points, on some systems.
                                          CGContextDrawImage(context, CGContextGetClipBoundingBox(context), (__bridge CGImageRef)owned);
                                          return YES;
                                      }],
            nil);
}

@end
