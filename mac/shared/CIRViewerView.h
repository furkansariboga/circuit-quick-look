#import <Cocoa/Cocoa.h>

NS_ASSUME_NONNULL_BEGIN

// Shows a file, with zoom and move for a mouse and a trackpad, and a list of the
// layers of a board or of the symbols in a library.
@interface CIRViewerView : NSView

// Loads in the background and shows a spinner, or a message if it fails.
// `completion` runs on the main thread, and not at all after a newer load.
- (void)loadURL:(NSURL *)url completion:(nullable void (^)(NSError *_Nullable error))completion;
- (void)cancel;
// A preview that is hidden while it loads goes on when it is shown again.
- (void)suspend;
- (void)resume;

// For tests.
@property(nonatomic, readonly) NSView *eventView;
@property(nonatomic, readonly) NSDictionary<NSString *, NSNumber *> *cameraState;
@property(nonatomic, readonly) NSString *infoText, *messageText;
@property(nonatomic, readonly) NSInteger rowCount;
@property(nonatomic, readonly) NSString *selectedName;
@property(nonatomic) BOOL usesGraphicsCard;  // set it before loading
- (void)selectRow:(NSInteger)row;
- (void)setRow:(NSInteger)row visible:(BOOL)visible only:(BOOL)only;
- (void)showBack:(BOOL)back;
- (BOOL)rowIsVisible:(NSInteger)row;
- (nullable CGImageRef)newSnapshot CF_RETURNS_RETAINED;  // the drawing alone

@end

NS_ASSUME_NONNULL_END
