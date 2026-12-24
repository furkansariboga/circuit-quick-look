#import <Cocoa/Cocoa.h>

#import "circuit_core.h"

NS_ASSUME_NONNULL_BEGIN

// One picture: a board, a page, a footprint or a symbol.
@interface CIRLoadedDrawing : NSObject
@property(nonatomic, readonly) const CIRDrawing *handle;
@property(nonatomic, readonly) CIRView view;
@property(nonatomic, readonly) NSString *summary;
@property(nonatomic, readonly) NSString *note;
@end

// A file. Can be used on any thread.
@interface CIRLoadedDocument : NSObject

+ (nullable instancetype)documentWithContentsOfURL:(NSURL *)url cancelled:(BOOL (^)(void))cancelled error:(NSError **)error;

@property(nonatomic, readonly) CIRKind kind;
@property(nonatomic, readonly) NSUInteger itemCount;
- (NSString *)nameOfItem:(NSUInteger)index;
- (NSString *)descriptionOfItem:(NSUInteger)index;
- (nullable CIRLoadedDrawing *)drawItem:(NSUInteger)index cancelled:(BOOL (^)(void))cancelled error:(NSError **)error;

@end

// Draws without a graphics card. `visible` can be NULL.
CGImageRef _Nullable CIRNewImage(CIRLoadedDrawing *drawing, const CIRCamera *camera, uint32_t width, uint32_t height, double pixelsPerPoint, BOOL dark,
                                 const bool *_Nullable visible) CF_RETURNS_RETAINED;

NS_ASSUME_NONNULL_END
