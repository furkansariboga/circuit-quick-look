#import "CIRRenderer.h"

#import <simd/simd.h>

#include <algorithm>

const MTLPixelFormat CIRColorFormat = MTLPixelFormatBGRA8Unorm, CIRStencilFormat = MTLPixelFormatStencil8;
const NSUInteger CIRSampleCount = 4;

// Compiled when the first drawing is shown. This way the build needs no Metal
// compiler, and one source works on every macOS version and graphics card.
static NSString *const kShaders = @R"(
#include <metal_stdlib>
using namespace metal;

struct Uniforms {
    float2 scale;     // from millimeters to the picture, which goes from -1 to 1
    float2 shift;
    float2 pixels;    // from millimeters to pixels, without a sign
    float thinnest;   // half the width of the thinnest line, in pixels
    float smallest;   // the height of the smallest text, in pixels
    float4 color;
};
struct Segment { packed_float2 a, b; float radius, detail; };
struct Vertex { packed_float2 position; float detail; };

struct Capsule {
    float4 position [[position]];
    float2 place [[sample_perspective]];  // along and across the line, in pixels
    float length [[flat]];
    float radius [[flat]];
};

static bool hidden(float detail, constant Uniforms &u) { return detail > 0 && detail * u.pixels.x < u.smallest; }

vertex Capsule line_vertex(uint corner [[vertex_id]], uint i [[instance_id]], device const Segment *segments [[buffer(0)]],
                           constant Uniforms &u [[buffer(1)]]) {
    device const Segment &s = segments[i];
    Capsule out;
    float2 a = float2(s.a), d = (float2(s.b) - a) * u.pixels;
    float l = length(d), r = max(s.radius * u.pixels.x, u.thinnest);
    float2 along = l > 1e-6 ? d / l : float2(1, 0), across = float2(-along.y, along.x);
    // One pixel more on each side, for the samples at the edge.
    float x = corner & 1 ? l + r + 1 : -r - 1, y = corner & 2 ? r + 1 : -r - 1;
    float2 p = a + (along * x + across * y) / u.pixels;
    out.position = float4(p * u.scale + u.shift, 0, 1);
    if (hidden(s.detail, u)) out.position = float4(2, 2, 0, 1);
    out.place = float2(x, y);
    out.length = l;
    out.radius = r;
    return out;
}
fragment float4 line_fragment(Capsule in [[stage_in]], constant Uniforms &u [[buffer(1)]]) {
    float2 d = float2(in.place.x - clamp(in.place.x, 0.0, in.length), in.place.y);
    if (dot(d, d) > in.radius * in.radius) discard_fragment();
    return u.color;
}

vertex float4 area_vertex(uint i [[vertex_id]], device const Vertex *vertices [[buffer(0)]], constant Uniforms &u [[buffer(1)]]) {
    if (hidden(vertices[i].detail, u)) return float4(2, 2, 0, 1);
    return float4(float2(vertices[i].position) * u.scale + u.shift, 0, 1);
}
fragment float4 area_fragment(constant Uniforms &u [[buffer(1)]]) { return u.color; }

struct Textured {
    float4 position [[position]];
    float2 place;
};
vertex Textured picture_vertex(uint corner [[vertex_id]], constant float4 &box [[buffer(0)]], constant Uniforms &u [[buffer(1)]]) {
    Textured out;
    out.place = float2(corner & 1, corner >> 1);
    out.position = float4(mix(box.xy, box.zw, out.place) * u.scale + u.shift, 0, 1);
    return out;
}
fragment float4 picture_fragment(Textured in [[stage_in]], texture2d<float> picture [[texture(0)]]) {
    constexpr sampler smooth(filter::linear, mip_filter::linear);
    return picture.sample(smooth, in.place);
}
)";

namespace {
struct Uniforms {
    simd_float2 scale, shift, pixels;
    float thinnest, smallest;
    simd_float4 color;
};
constexpr float kSmallestText = 2.5f;  // as in core/src/raster.rs

simd_float4 colorOf(const uint8_t c[4]) { return simd_make_float4(c[0], c[1], c[2], c[3]) / 255; }
}  // namespace

@implementation CIRRenderer {
    CIRLoadedDrawing *_drawing;
    id<MTLDevice> _device;
    id<MTLRenderPipelineState> _lines, _areas, _pictures;
    id<MTLDepthStencilState> _once;
    id<MTLBuffer> _segments, _vertices;
    NSArray<id<MTLTexture>> *_textures;
}

static id<MTLRenderPipelineState> pipeline(id<MTLDevice> device, NSString *name) {
    static NSCache<NSString *, id> *known;
    static dispatch_once_t once;
    dispatch_once(&once, ^{ known = [[NSCache alloc] init]; });
    NSString *key = [NSString stringWithFormat:@"%llu %@", device.registryID, name];
    @synchronized(known) {
        id<MTLRenderPipelineState> state = [known objectForKey:key];
        if (state) return state;
        NSString *libraryKey = [NSString stringWithFormat:@"%llu", device.registryID];
        id<MTLLibrary> library = [known objectForKey:libraryKey];
        NSError *error = nil;
        if (!library) library = [device newLibraryWithSource:kShaders options:nil error:&error];
        if (!library) {
            NSLog(@"Circuit Quick Look: %@", error.localizedDescription);
            return nil;
        }
        [known setObject:library forKey:libraryKey];
        MTLRenderPipelineDescriptor *d = [[MTLRenderPipelineDescriptor alloc] init];
        d.vertexFunction = [library newFunctionWithName:[name stringByAppendingString:@"_vertex"]];
        d.fragmentFunction = [library newFunctionWithName:[name stringByAppendingString:@"_fragment"]];
        MTLRenderPipelineColorAttachmentDescriptor *color = d.colorAttachments[0];
        color.pixelFormat = CIRColorFormat;
        color.blendingEnabled = YES;
        color.sourceRGBBlendFactor = MTLBlendFactorSourceAlpha;
        color.destinationRGBBlendFactor = MTLBlendFactorOneMinusSourceAlpha;
        color.sourceAlphaBlendFactor = MTLBlendFactorOne;
        color.destinationAlphaBlendFactor = MTLBlendFactorOneMinusSourceAlpha;
        d.stencilAttachmentPixelFormat = CIRStencilFormat;
        d.sampleCount = CIRSampleCount;
        state = [device newRenderPipelineStateWithDescriptor:d error:&error];
        if (state) [known setObject:state forKey:key];
        else NSLog(@"Circuit Quick Look: %@", error.localizedDescription);
        return state;
    }
}

- (instancetype)initWithDrawing:(CIRLoadedDrawing *)drawing device:(id<MTLDevice>)device {
    if (!(self = [super init])) return nil;
    _drawing = drawing;
    _device = device;
    _lines = pipeline(device, @"line");
    _areas = pipeline(device, @"area");
    _pictures = pipeline(device, @"picture");
    // Every batch paints a pixel only where it did not paint before.
    MTLDepthStencilDescriptor *d = [[MTLDepthStencilDescriptor alloc] init];
    MTLStencilDescriptor *s = [[MTLStencilDescriptor alloc] init];
    s.stencilCompareFunction = MTLCompareFunctionNotEqual;
    s.depthStencilPassOperation = MTLStencilOperationReplace;
    d.frontFaceStencil = d.backFaceStencil = s;
    _once = [device newDepthStencilStateWithDescriptor:d];
    CIRView v = drawing.view;
    __block BOOL ok = _lines && _areas && _pictures && _once;
    id<MTLBuffer> (^buffer)(const void *, size_t) = ^id<MTLBuffer>(const void *bytes, size_t length) {
        if (length == 0) return nil;
        id<MTLBuffer> b = length <= device.maxBufferLength ? [device newBufferWithBytes:bytes length:length options:MTLResourceStorageModeShared] : nil;
        if (!b) ok = NO;
        return b;
    };
    _segments = buffer(v.segments, v.segmentCount * sizeof(CIRSegment));
    _vertices = buffer(v.vertices, v.vertexCount * sizeof(CIRVertex));
    NSMutableArray *textures = [NSMutableArray array];
    for (size_t i = 0; i < v.pictureCount; ++i) {
        CIRPicture p;
        circuit_drawing_picture(drawing.handle, i, &p);
        MTLTextureDescriptor *t = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA8Unorm width:p.width height:p.height mipmapped:NO];
        id<MTLTexture> texture = [device newTextureWithDescriptor:t];
        if (!texture) return nil;
        [texture replaceRegion:MTLRegionMake2D(0, 0, p.width, p.height) mipmapLevel:0 withBytes:p.pixels bytesPerRow:p.width * 4];
        [textures addObject:texture];
    }
    _textures = textures;
    return ok ? self : nil;
}

+ (MTLClearColor)backgroundOf:(CIRLoadedDrawing *)drawing dark:(BOOL)dark {
    CIRView v = drawing.view;
    const uint8_t *c = dark ? v.dark : v.light;
    return MTLClearColorMake(c[0] / 255.0, c[1] / 255.0, c[2] / 255.0, 1);
}

- (void)drawInPass:(MTLRenderPassDescriptor *)pass
             queue:(id<MTLCommandQueue>)queue
            camera:(const CIRCameraState &)camera
              size:(CGSize)size
             scale:(CGFloat)scale
              dark:(BOOL)dark
           visible:(const bool *)visible
           present:(id<MTLDrawable>)drawable {
    CIRView v = _drawing.view;
    double k = camera.scale * scale, sign = camera.mirrored ? -1 : 1;
    Uniforms u;
    u.scale = simd_make_float2((float)(sign * 2 * k / size.width), (float)(-2 * k / size.height));
    u.shift = simd_make_float2((float)((v.origin[0] - camera.center[0]) * sign * 2 * k / size.width), (float)((camera.center[1] - v.origin[1]) * 2 * k / size.height));
    u.pixels = simd_make_float2((float)k, (float)k);
    u.thinnest = (float)(scale / 2);
    u.smallest = kSmallestText * (float)std::max(1.0, scale / 1.5);

    id<MTLCommandBuffer> commands = [queue commandBuffer];
    id<MTLRenderCommandEncoder> encoder = [commands renderCommandEncoderWithDescriptor:pass];
    [encoder setDepthStencilState:_once];
    const uint32_t *order = camera.mirrored ? v.back : v.front;
    size_t count = camera.mirrored ? v.backCount : v.frontCount;
    uint32_t painted = 0;
    for (size_t i = 0; i < count; ++i) {
        const CIRBatch &b = v.batches[order[i]];
        if (!visible[b.layer]) continue;
        // There are 255 numbers. So many batches are only in odd files, where the
        // reuse of a number can at most leave out some overlapping areas.
        [encoder setStencilReferenceValue:1 + painted++ % 255];
        u.color = colorOf(dark ? b.dark : b.light);
        [encoder setVertexBytes:&u length:sizeof u atIndex:1];
        [encoder setFragmentBytes:&u length:sizeof u atIndex:1];
        if (b.picture >= 0) {
            CIRPicture p;
            circuit_drawing_picture(_drawing.handle, (size_t)b.picture, &p);
            simd_float4 box = simd_make_float4(p.min[0], p.min[1], p.max[0], p.max[1]);
            [encoder setRenderPipelineState:_pictures];
            [encoder setVertexBytes:&box length:sizeof box atIndex:0];
            [encoder setFragmentTexture:_textures[(NSUInteger)b.picture] atIndex:0];
            [encoder drawPrimitives:MTLPrimitiveTypeTriangleStrip vertexStart:0 vertexCount:4];
        }
        if (b.vertexCount) {
            [encoder setRenderPipelineState:_areas];
            [encoder setVertexBuffer:_vertices offset:b.firstVertex * sizeof(CIRVertex) atIndex:0];
            [encoder drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:b.vertexCount];
        }
        if (b.segmentCount) {
            [encoder setRenderPipelineState:_lines];
            [encoder setVertexBuffer:_segments offset:b.firstSegment * sizeof(CIRSegment) atIndex:0];
            [encoder drawPrimitives:MTLPrimitiveTypeTriangleStrip vertexStart:0 vertexCount:4 instanceCount:b.segmentCount];
        }
    }
    [encoder endEncoding];
    if (drawable) [commands presentDrawable:drawable];
    [commands commit];
    if (!drawable) [commands waitUntilCompleted];
}

- (CGImageRef)newImageWithQueue:(id<MTLCommandQueue>)queue
                         camera:(const CIRCameraState &)camera
                           size:(CGSize)size
                          scale:(CGFloat)scale
                           dark:(BOOL)dark
                        visible:(const bool *)visible {
    NSUInteger w = (NSUInteger)size.width, h = (NSUInteger)size.height;
    if (w == 0 || h == 0) return nil;
    id<MTLTexture> (^texture)(MTLPixelFormat, NSUInteger) = ^(MTLPixelFormat format, NSUInteger samples) {
        MTLTextureDescriptor *d = [MTLTextureDescriptor texture2DDescriptorWithPixelFormat:format width:w height:h mipmapped:NO];
        d.usage = MTLTextureUsageRenderTarget;
        d.storageMode = MTLStorageModePrivate;
        if (samples > 1) d.textureType = MTLTextureType2DMultisample;
        d.sampleCount = samples;
        return [self->_device newTextureWithDescriptor:d];
    };
    id<MTLTexture> result = texture(CIRColorFormat, 1);
    MTLRenderPassDescriptor *pass = [MTLRenderPassDescriptor renderPassDescriptor];
    pass.colorAttachments[0].texture = texture(CIRColorFormat, CIRSampleCount);
    pass.colorAttachments[0].resolveTexture = result;
    pass.colorAttachments[0].loadAction = MTLLoadActionClear;
    pass.colorAttachments[0].storeAction = MTLStoreActionMultisampleResolve;
    pass.colorAttachments[0].clearColor = [CIRRenderer backgroundOf:_drawing dark:dark];
    pass.stencilAttachment.texture = texture(CIRStencilFormat, CIRSampleCount);
    pass.stencilAttachment.loadAction = MTLLoadActionClear;
    pass.stencilAttachment.storeAction = MTLStoreActionDontCare;
    pass.stencilAttachment.clearStencil = 0;
    [self drawInPass:pass queue:queue camera:camera size:size scale:scale dark:dark visible:visible present:nil];

    id<MTLBuffer> bytes = [_device newBufferWithLength:w * h * 4 options:MTLResourceStorageModeShared];
    if (!bytes || !result) return nil;
    id<MTLCommandBuffer> commands = [queue commandBuffer];
    id<MTLBlitCommandEncoder> copy = [commands blitCommandEncoder];
    [copy copyFromTexture:result sourceSlice:0 sourceLevel:0 sourceOrigin:MTLOriginMake(0, 0, 0) sourceSize:MTLSizeMake(w, h, 1)
                 toBuffer:bytes destinationOffset:0 destinationBytesPerRow:w * 4 destinationBytesPerImage:w * h * 4];
    [copy endEncoding];
    [commands commit];
    [commands waitUntilCompleted];
    CGDataProviderRef provider = CGDataProviderCreateWithCFData((__bridge CFDataRef)[NSData dataWithBytes:bytes.contents length:w * h * 4]);
    CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGImageRef image = CGImageCreate(w, h, 8, 32, w * 4, space, (CGBitmapInfo)kCGImageAlphaNoneSkipFirst | kCGBitmapByteOrder32Little,
                                     provider, nullptr, true, kCGRenderingIntentDefault);
    CGColorSpaceRelease(space);
    CGDataProviderRelease(provider);
    return image;
}

@end
