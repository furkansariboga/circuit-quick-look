#import <MetalKit/MetalKit.h>

#import "CIRDocument.h"

NS_ASSUME_NONNULL_BEGIN

extern const MTLPixelFormat CIRColorFormat, CIRStencilFormat;
extern const NSUInteger CIRSampleCount;

// Draws one drawing with Metal.
@interface CIRRenderer : NSObject

// nil if the graphics card can't do it. Can be called on any thread.
- (nullable instancetype)initWithDrawing:(CIRLoadedDrawing *)drawing device:(id<MTLDevice>)device;

+ (MTLClearColor)backgroundOf:(CIRLoadedDrawing *)drawing dark:(BOOL)dark;

// `size` is in pixels. `visible` has an entry for each layer.
- (void)drawInPass:(MTLRenderPassDescriptor *)pass
             queue:(id<MTLCommandQueue>)queue
            camera:(const CIRCameraState &)camera
              size:(CGSize)size
             scale:(CGFloat)scale
              dark:(BOOL)dark
           visible:(const bool *)visible
           present:(nullable id<MTLDrawable>)drawable;

// The same into a picture, for tests and for the pictures in the README.
- (nullable CGImageRef)newImageWithQueue:(id<MTLCommandQueue>)queue
                                  camera:(const CIRCameraState &)camera
                                    size:(CGSize)size
                                   scale:(CGFloat)scale
                                    dark:(BOOL)dark
                                 visible:(const bool *)visible CF_RETURNS_RETAINED;

@end

NS_ASSUME_NONNULL_END
