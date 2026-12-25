// Shows the sample files, sends event objects to the viewer and checks what it
// does. No window appears on the screen.
//
//   viewer-test <samples> <directory for pictures> [another file ...]
#import <Cocoa/Cocoa.h>

#import "CIRViewerView.h"

static int failures = 0;
#define CHECK(condition)                                                                       \
    do {                                                                                       \
        if (!(condition)) ++failures, printf("line %d: failed: %s\n", __LINE__, #condition); \
    } while (0)

// AppKit has no public way to make these events.
@interface GestureEvent : NSEvent
@property(nonatomic) NSPoint point;
@property(nonatomic) CGFloat amount;
@end
@implementation GestureEvent
- (NSPoint)locationInWindow { return self.point; }
- (CGFloat)magnification { return self.amount; }
@end

static NSWindow *window;
static CIRViewerView *viewer;

static void mouse(NSEventType type, CGFloat x, CGFloat y, NSEventModifierFlags flags, NSInteger clicks) {
    NSEvent *e = [NSEvent mouseEventWithType:type location:NSMakePoint(x, y) modifierFlags:flags timestamp:0
                                windowNumber:window.windowNumber context:nil eventNumber:0 clickCount:clicks pressure:1];
    NSView *v = [viewer hitTest:NSMakePoint(x, y)];
    CHECK(v == viewer.eventView);
    switch (type) {
        case NSEventTypeLeftMouseDown: [v mouseDown:e]; break;
        case NSEventTypeLeftMouseDragged: [v mouseDragged:e]; break;
        case NSEventTypeLeftMouseUp: [v mouseUp:e]; break;
        case NSEventTypeRightMouseDown: [v rightMouseDown:e]; break;
        case NSEventTypeRightMouseDragged: [v rightMouseDragged:e]; break;
        default: abort();
    }
}
static void drag(CGFloat dx, CGFloat dy, NSEventModifierFlags flags) {
    mouse(NSEventTypeLeftMouseDown, 400, 250, flags, 1);
    for (int i = 1; i <= 5; ++i) mouse(NSEventTypeLeftMouseDragged, 400 + dx * i / 5, 250 + dy * i / 5, flags, 1);
    mouse(NSEventTypeLeftMouseUp, 400 + dx, 250 + dy, flags, 1);
}
static void scroll(int dx, int dy, bool trackpad, CGEventFlags flags) {
    CGEventRef e = CGEventCreateScrollWheelEvent(nullptr, trackpad ? kCGScrollEventUnitPixel : kCGScrollEventUnitLine, 2, dy, dx);
    if (trackpad) {
        CGEventSetIntegerValueField(e, kCGScrollWheelEventIsContinuous, 1);
        CGEventSetIntegerValueField(e, kCGScrollWheelEventScrollPhase, 2);  // changed
    }
    CGEventSetFlags(e, flags);
    [viewer.eventView scrollWheel:[NSEvent eventWithCGEvent:e]];
    CFRelease(e);
}
static double value(NSString *key) { return viewer.cameraState[key].doubleValue; }
static double before(NSDictionary *a, NSString *key) { return [a[key] doubleValue]; }
static bool near(double a, double b) { return fabs(a - b) < 1e-6 * (1 + fabs(b)); }
static bool zoomed(NSDictionary *a) { return !near(before(a, @"scale"), value(@"scale")); }
static bool moved(NSDictionary *a) { return !near(before(a, @"x"), value(@"x")) || !near(before(a, @"y"), value(@"y")); }

static void wait(BOOL (^done)(void)) {
    NSDate *limit = [NSDate dateWithTimeIntervalSinceNow:30];
    while (!done() && limit.timeIntervalSinceNow > 0) [NSRunLoop.currentRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.01]];
    CHECK(done());
}
static NSError *load(NSString *path) {
    __block NSError *result = nil;
    __block BOOL done = NO;
    [viewer loadURL:[NSURL fileURLWithPath:path] completion:^(NSError *error) { result = error; done = YES; }];
    wait(^{ return done; });
    return result;
}

// The whole view: the drawing, and over it what AppKit draws.
static NSBitmapImageRep *picture(NSString *saveTo) {
    id drawing = CFBridgingRelease([viewer newSnapshot]);
    CHECK(drawing != nil);
    NSBitmapImageRep *rep = [[NSBitmapImageRep alloc] initWithCGImage:(__bridge CGImageRef)drawing];
    if (saveTo) {
        [viewer layoutSubtreeIfNeeded];
        NSImage *image = [[NSImage alloc] initWithSize:viewer.bounds.size];
        [image addRepresentation:rep];
        NSBitmapImageRep *all = [[NSBitmapImageRep alloc] initWithBitmapDataPlanes:nullptr pixelsWide:rep.pixelsWide pixelsHigh:rep.pixelsHigh bitsPerSample:8
                                                                   samplesPerPixel:4 hasAlpha:YES isPlanar:NO colorSpaceName:NSDeviceRGBColorSpace bytesPerRow:0 bitsPerPixel:0];
        all.size = viewer.bounds.size;
        [NSGraphicsContext saveGraphicsState];
        NSGraphicsContext.currentContext = [NSGraphicsContext graphicsContextWithBitmapImageRep:all];
        [image drawInRect:viewer.bounds];
        for (NSView *v in viewer.subviews) {
            if (v.hidden || v == viewer.eventView || NSEqualRects(v.frame, viewer.bounds) || NSIsEmptyRect(v.frame) ||
                [v isKindOfClass:NSProgressIndicator.class]) continue;
            if ([v isKindOfClass:NSTextField.class]) {
                if (@available(macOS 11, *)) [viewer.effectiveAppearance performAsCurrentDrawingAppearance:^{ [((NSTextField *)v).attributedStringValue drawInRect:v.frame]; }];
                continue;
            }
            NSBitmapImageRep *part = [[NSBitmapImageRep alloc] initWithBitmapDataPlanes:nullptr pixelsWide:(NSInteger)ceil(v.bounds.size.width * 2)
                                                                             pixelsHigh:(NSInteger)ceil(v.bounds.size.height * 2) bitsPerSample:8 samplesPerPixel:4
                                                                               hasAlpha:YES isPlanar:NO colorSpaceName:NSDeviceRGBColorSpace bytesPerRow:0 bitsPerPixel:0];
            part.size = v.bounds.size;
            memset(part.bitmapData, 0, (size_t)(part.bytesPerRow * part.pixelsHigh));
            [v cacheDisplayInRect:v.bounds toBitmapImageRep:part];
            [part drawInRect:v.frame];
        }
        [NSGraphicsContext restoreGraphicsState];
        [[all representationUsingType:NSBitmapImageFileTypePNG properties:@{}] writeToFile:saveTo atomically:YES];
    }
    return rep;
}
// How much of the picture differs from the background.
static double coverage(NSBitmapImageRep *r) {
    NSColor *background = [r colorAtX:1 y:1];
    int hits = 0, total = 0;
    for (NSInteger y = 0; y < r.pixelsHigh; y += 5)
        for (NSInteger x = 0; x < r.pixelsWide; x += 5, ++total) {
            NSColor *c = [r colorAtX:x y:y];
            hits += fabs(c.redComponent - background.redComponent) + fabs(c.greenComponent - background.greenComponent) +
                        fabs(c.blueComponent - background.blueComponent) > 0.05;
        }
    return total ? (double)hits / total : 0;
}
static double difference(NSBitmapImageRep *a, NSBitmapImageRep *b) {
    double sum = 0;
    int total = 0;
    for (NSInteger y = 0; y < a.pixelsHigh; y += 5)
        for (NSInteger x = 0; x < a.pixelsWide; x += 5, ++total) {
            NSColor *c = [a colorAtX:x y:y], *d = [b colorAtX:x y:y];
            sum += (fabs(c.redComponent - d.redComponent) + fabs(c.greenComponent - d.greenComponent) + fabs(c.blueComponent - d.blueComponent)) / 3;
        }
    return total ? sum / total : 1;
}

// Whether a view of this class, or a button with this title, can be seen.
static bool shows(NSView *view, Class kind, NSString *title) {
    if (view.hidden) return false;
    if ([view isKindOfClass:kind] && (!title || [((NSButton *)view).title isEqual:title])) return true;
    for (NSView *v in view.subviews)
        if (shows(v, kind, title)) return true;
    return false;
}

int main(int argc, char **argv) {
    @autoreleasepool {
        if (argc < 3) return 64;
        NSString *samples = @(argv[1]), *output = @(argv[2]);
        [NSFileManager.defaultManager createDirectoryAtPath:output withIntermediateDirectories:YES attributes:nil error:nil];
        [NSApplication sharedApplication];
        NSApp.activationPolicy = NSApplicationActivationPolicyProhibited;
        window = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 900, 640) styleMask:NSWindowStyleMaskTitled
                                               backing:NSBackingStoreBuffered defer:NO];
        window.opaque = NO;  // for the pictures: AppKit draws the window behind each control
        window.backgroundColor = NSColor.clearColor;
        viewer = [[CIRViewerView alloc] initWithFrame:NSMakeRect(0, 0, 900, 640)];
        window.contentView = viewer;

        if (argc > 3) {  // only pictures of the given files
            for (int i = 3; i < argc; ++i) {
                NSString *path = @(argv[i]);
                CFAbsoluteTime start = CFAbsoluteTimeGetCurrent();
                NSError *error = load(path);
                double loaded = CFAbsoluteTimeGetCurrent() - start;
                start = CFAbsoluteTimeGetCurrent();
                if (!error) CGImageRelease([viewer newSnapshot]);
                double drawn = CFAbsoluteTimeGetCurrent() - start;
                printf("%s: %s, opened in %.0f ms, first picture %.0f ms\n", path.lastPathComponent.UTF8String,
                       error ? error.localizedDescription.UTF8String : viewer.infoText.UTF8String, loaded * 1000, drawn * 1000);
                if (!error) picture([output stringByAppendingFormat:@"/%@.png", path.lastPathComponent]);
            }
            return 0;
        }

        NSArray *names = @[ @"sensor-node.kicad_pcb", @"sensor-node.kicad_sch", @"connector.kicad_mod", @"symbols.kicad_sym", @"old-format.kicad_pcb" ];
        for (NSString *look in @[ @"light", @"dark" ]) {
            window.appearance = [NSAppearance appearanceNamed:[look isEqual:@"dark"] ? NSAppearanceNameDarkAqua : NSAppearanceNameAqua];
            for (NSString *name in names) {
                NSString *path = [samples stringByAppendingPathComponent:name];
                viewer.usesGraphicsCard = YES;
                CHECK(load(path) == nil);
                NSBitmapImageRep *metal = picture([output stringByAppendingFormat:@"/%@-%@.png", name, look]);
                double c = coverage(metal);
                // The drawing without a graphics card has to look the same.
                viewer.usesGraphicsCard = NO;
                CHECK(load(path) == nil);
                NSBitmapImageRep *plain = picture(nil);
                CHECK(plain.pixelsWide == metal.pixelsWide && plain.pixelsHigh == metal.pixelsHigh);
                double d = difference(metal, plain);
                printf("%s (%s) covers %.0f%% of the view, %.2f%% different without Metal\n", name.UTF8String, look.UTF8String, c * 100, d * 100);
                CHECK(c > 0.005 && c < 0.95);
                CHECK(d < 0.012);
                viewer.usesGraphicsCard = YES;
            }
        }
        window.appearance = [NSAppearance appearanceNamed:NSAppearanceNameAqua];

        NSString *board = [samples stringByAppendingPathComponent:names[0]];
        CHECK(load(board) == nil);
        NSDictionary *fitted = viewer.cameraState, *s;
        NSBitmapImageRep *front = picture(nil);
        // Nothing moves until the user does something.
        [NSRunLoop.currentRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:1]];
        CHECK([viewer.cameraState isEqual:fitted]);
        CHECK(near(value(@"magnification"), 1));

        s = viewer.cameraState, drag(60, 20, 0);
        CHECK(near(value(@"x"), before(s, @"x") - 60 / value(@"scale")) && near(value(@"y"), before(s, @"y") + 20 / value(@"scale")) && !zoomed(s));
        s = viewer.cameraState, drag(0, 40, NSEventModifierFlagOption);
        CHECK(value(@"scale") > before(s, @"scale"));
        s = viewer.cameraState;
        mouse(NSEventTypeRightMouseDown, 400, 200, 0, 1), mouse(NSEventTypeRightMouseDragged, 440, 230, 0, 1);
        CHECK(moved(s) && !zoomed(s));
        // Double-click shows everything again.
        mouse(NSEventTypeLeftMouseDown, 400, 200, 0, 2), mouse(NSEventTypeLeftMouseUp, 400, 200, 0, 2);
        CHECK([viewer.cameraState isEqual:fitted]);

        s = viewer.cameraState, scroll(0, 3, false, 0);  // a wheel, rolled away
        CHECK(value(@"scale") > before(s, @"scale"));
        s = viewer.cameraState, scroll(0, -3, false, 0);
        CHECK(value(@"scale") < before(s, @"scale"));
        s = viewer.cameraState, scroll(25, 10, true, 0);  // two fingers
        CHECK(moved(s) && !zoomed(s));
        s = viewer.cameraState, scroll(0, 10, true, kCGEventFlagMaskAlternate);
        CHECK(zoomed(s));

        // Zooming keeps the place under the pointer.
        GestureEvent *g = [[GestureEvent alloc] init];
        g.point = NSMakePoint(600, 420);
        g.amount = 0.3;
        s = viewer.cameraState, [viewer.eventView magnifyWithEvent:g];
        CHECK(near(value(@"scale") / before(s, @"scale"), 1.3));
        double dx = 600 - 450;
        CHECK(near(before(s, @"x") + dx / before(s, @"scale"), value(@"x") + dx / value(@"scale")));
        [viewer.eventView smartMagnifyWithEvent:g];
        CHECK([viewer.cameraState isEqual:fitted]);

        // The other side, and layers.
        [viewer showBack:YES];
        CHECK(value(@"mirrored") == 1 && near(value(@"magnification"), 1));
        NSBitmapImageRep *back = picture([output stringByAppendingString:@"/back.png"]);
        CHECK(difference(front, back) > 0.01);
        s = viewer.cameraState, drag(60, 0, 0);
        CHECK(near(value(@"x"), before(s, @"x") + 60 / value(@"scale")));  // the drawing follows the pointer
        [viewer.eventView smartMagnifyWithEvent:g];
        [viewer showBack:NO];
        CHECK([viewer.cameraState isEqual:fitted]);
        CHECK(viewer.rowCount > 4);
        [viewer setRow:0 visible:NO only:NO];
        CHECK(![viewer rowIsVisible:0] && [viewer rowIsVisible:1]);
        CHECK(difference(front, picture(nil)) > 0.002);
        [viewer setRow:0 visible:YES only:YES];
        CHECK([viewer rowIsVisible:0] && ![viewer rowIsVisible:1] && ![viewer rowIsVisible:viewer.rowCount - 1]);
        picture([output stringByAppendingString:@"/one-layer.png"]);
        [viewer setRow:0 visible:YES only:YES];
        CHECK([viewer rowIsVisible:0] && [viewer rowIsVisible:1] && [viewer rowIsVisible:viewer.rowCount - 1]);

        // A library shows the symbol that the user chooses.
        CHECK(load([samples stringByAppendingPathComponent:names[3]]) == nil);
        CHECK(viewer.rowCount > 1);
        NSString *first = viewer.infoText;
        for (NSInteger row = viewer.rowCount - 1; row >= 0; --row) {
            [viewer selectRow:row];
            wait(^{ return [viewer.infoText hasPrefix:viewer.selectedName]; });
            picture([output stringByAppendingFormat:@"/symbol-%ld.png", (long)row]);
        }
        wait(^{ return [viewer.infoText isEqual:first]; });

        // Quick Look keeps the keyboard, and dragging doesn't move the window.
        CHECK(!viewer.eventView.acceptsFirstResponder && !viewer.eventView.mouseDownCanMoveWindow);
        CHECK([viewer.eventView acceptsFirstMouse:nil]);

        CHECK(load(board) == nil);
        [window setContentSize:NSMakeSize(200, 120)];  // a Finder column
        for (NSView *v in viewer.subviews)
            if ([v isKindOfClass:NSVisualEffectView.class]) CHECK(v.hidden);
        CHECK(near(value(@"magnification"), 1));
        picture([output stringByAppendingString:@"/column.png"]);
        [window setContentSize:NSMakeSize(900, 640)];

        // Damaged files get a message, and no tools on top of it.
        NSString *damaged = [NSTemporaryDirectory() stringByAppendingPathComponent:[NSUUID.UUID.UUIDString stringByAppendingString:@".kicad_pcb"]];
        NSData *whole = [NSData dataWithContentsOfFile:board];
        for (NSNumber *size in @[ @0, @5, @100, @(whole.length / 2) ]) {
            [[whole subdataWithRange:NSMakeRange(0, size.unsignedIntegerValue)] writeToFile:damaged atomically:YES];
            NSError *error = load(damaged);
            printf("%d bytes: %s\n", size.intValue, error ? error.localizedDescription.UTF8String : viewer.infoText.UTF8String);
            if (error) CHECK(viewer.messageText.length > 10 && viewer.infoText.length == 0);
        }
        [NSFileManager.defaultManager removeItemAtPath:damaged error:nil];
        CHECK(load(@"/nonexistent/a.kicad_pcb") != nil);
        [window setContentSize:NSMakeSize(610, 410)];
        for (NSView *v in viewer.subviews)
            if ([v isKindOfClass:NSVisualEffectView.class]) CHECK(v.hidden);
        [window setContentSize:NSMakeSize(900, 640)];

        // A preview that is hidden while it loads goes on when it is shown again.
        __block BOOL loaded = NO;
        [viewer loadURL:[NSURL fileURLWithPath:board] completion:^(NSError *error) { loaded = YES; }];
        [viewer suspend];
        [NSRunLoop.currentRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.5]];
        CHECK(!loaded && viewer.infoText.length == 0);
        [viewer resume];
        wait(^{ return (BOOL)(viewer.infoText.length > 0); });
        // One that is already loaded keeps its drawing.
        NSString *shown = viewer.infoText;
        s = viewer.cameraState;
        [viewer suspend];
        CHECK([viewer.infoText isEqual:shown]);
        [viewer resume];
        CHECK([viewer.infoText isEqual:shown] && [viewer.cameraState isEqual:s]);
        CHECK(coverage(picture(nil)) > 0.005);

        // An empty first symbol gets a message, but the list is there for the others.
        NSString *library = [NSTemporaryDirectory() stringByAppendingPathComponent:[NSUUID.UUID.UUIDString stringByAppendingString:@".kicad_sym"]];
        NSString *text = [NSString stringWithContentsOfFile:[samples stringByAppendingPathComponent:names[3]] encoding:NSUTF8StringEncoding error:nil];
        NSRange symbol = [text rangeOfString:@"(symbol "];
        text = [text stringByReplacingCharactersInRange:NSMakeRange(symbol.location, 0) withString:@"(symbol \"Empty\")\n  "];
        [text writeToFile:library atomically:YES encoding:NSUTF8StringEncoding error:nil];
        CHECK(load(library) != nil);
        CHECK(viewer.messageText.length > 0 && viewer.rowCount > 2 && [viewer.selectedName isEqual:@"Empty"]);
        CHECK(shows(viewer, NSTableView.class, nil));
        [viewer selectRow:1];
        wait(^{ return (BOOL)(viewer.infoText.length > 0 && [viewer.infoText hasPrefix:viewer.selectedName]); });
        CHECK(viewer.messageText.length == 0);
        CHECK(shows(viewer, NSButton.class, @"Symbols") || shows(viewer, NSButton.class, @"Semboller"));
        picture([output stringByAppendingString:@"/after-empty-symbol.png"]);
        [NSFileManager.defaultManager removeItemAtPath:library error:nil];

        // A new file while the last one is still loading.
        [viewer loadURL:[NSURL fileURLWithPath:board] completion:^(NSError *error) { CHECK(false); }];
        CHECK(load([samples stringByAppendingPathComponent:names[1]]) == nil);
    }
    printf(failures ? "%d checks failed\n" : "all checks passed\n", failures);
    return failures != 0;
}
