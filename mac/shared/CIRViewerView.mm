#import "CIRViewerView.h"

#import <os/log.h>

#import "CIRDocument.h"
#import "CIRRenderer.h"
#import "CIRText.h"

#include <atomic>
#include <cmath>
#include <cstring>
#include <memory>
#include <vector>

@interface CIRViewerView () <MTKViewDelegate, NSTableViewDataSource, NSTableViewDelegate>
- (void)moveBy:(NSPoint)delta;
- (void)zoomBy:(double)factor at:(NSPoint)point;
- (void)fit;
- (void)toggleLayer:(NSButton *)sender;
@end

// Takes the mouse and trackpad events for the picture.
@interface CIREventView : NSView
@property(nonatomic, weak) CIRViewerView *viewer;
@end

@implementation CIREventView {
    NSPoint _last, _start;
    BOOL _moved, _zooms;
}

// Quick Look moves its window when the background is dragged, and its panel
// isn't always the key window. Both must not get in the way.
- (BOOL)mouseDownCanMoveWindow { return NO; }
- (BOOL)acceptsFirstMouse:(NSEvent *)event { return YES; }
// Space, Escape and the arrow keys belong to Quick Look.
- (BOOL)acceptsFirstResponder { return NO; }

- (NSPoint)pointOf:(NSEvent *)event {
    NSPoint p = [self convertPoint:event.locationInWindow fromView:nil];
    return NSMakePoint(p.x - NSMidX(self.bounds), p.y - NSMidY(self.bounds));
}

- (void)beginDrag:(NSEvent *)event zooms:(BOOL)zooms {
    _last = _start = [self pointOf:event];
    _moved = NO;
    _zooms = zooms;
}
- (void)continueDrag:(NSEvent *)event {
    NSPoint p = [self pointOf:event];
    NSPoint delta = NSMakePoint(p.x - _last.x, p.y - _last.y);
    if (delta.x == 0 && delta.y == 0) return;
    _last = p;
    _moved = YES;
    if (_zooms) [self.viewer zoomBy:exp(delta.y * 0.01) at:_start];
    else [self.viewer moveBy:delta];
}

- (void)mouseDown:(NSEvent *)event { [self beginDrag:event zooms:(event.modifierFlags & NSEventModifierFlagOption) != 0]; }
- (void)mouseDragged:(NSEvent *)event { [self continueDrag:event]; }
- (void)mouseUp:(NSEvent *)event {
    if (event.clickCount == 2 && !_moved) [self.viewer fit];
}
- (void)rightMouseDown:(NSEvent *)event { [self beginDrag:event zooms:NO]; }
- (void)rightMouseDragged:(NSEvent *)event { [self continueDrag:event]; }
- (void)rightMouseUp:(NSEvent *)event {}
- (void)otherMouseDown:(NSEvent *)event { [self beginDrag:event zooms:NO]; }
- (void)otherMouseDragged:(NSEvent *)event { [self continueDrag:event]; }
- (void)otherMouseUp:(NSEvent *)event {}

- (void)scrollWheel:(NSEvent *)event {
    // A trackpad (and a Magic Mouse) reports phases, a wheel doesn't.
    BOOL touch = event.phase != NSEventPhaseNone || event.momentumPhase != NSEventPhaseNone;
    double dx = event.scrollingDeltaX, dy = event.scrollingDeltaY;
    if (touch && !(event.modifierFlags & (NSEventModifierFlagOption | NSEventModifierFlagCommand))) {
        [self.viewer moveBy:NSMakePoint(dx, -dy)];
        return;
    }
    double amount = fabs(dy) >= fabs(dx) ? dy : dx;  // Shift swaps the axes
    // Rolling the wheel away enlarges, whatever the scroll direction setting is.
    if (event.isDirectionInvertedFromDevice) amount = -amount;
    double step = event.hasPreciseScrollingDeltas ? 0.01 : 0.12;
    [self.viewer zoomBy:exp(MAX(-0.7, MIN(0.7, amount * step))) at:[self pointOf:event]];
}
- (void)magnifyWithEvent:(NSEvent *)event { [self.viewer zoomBy:MAX(0.2, 1 + event.magnification) at:[self pointOf:event]]; }
- (void)smartMagnifyWithEvent:(NSEvent *)event { [self.viewer fit]; }

- (BOOL)isAccessibilityElement { return YES; }
- (NSAccessibilityRole)accessibilityRole { return NSAccessibilityImageRole; }
- (NSString *)accessibilityLabel { return self.viewer.infoText; }

@end

// Controls that react to the first click, although Quick Look isn't active.
#define CIR_FIRST_CLICK(NAME, BASE)                          \
    @interface NAME : BASE                                   \
    @end                                                     \
    @implementation NAME                                     \
    -(BOOL)acceptsFirstMouse : (NSEvent *)event { return YES; } \
    -(BOOL)acceptsFirstResponder { return NO; }              \
    @end
CIR_FIRST_CLICK(CIRButton, NSButton)
CIR_FIRST_CLICK(CIRSegments, NSSegmentedControl)
CIR_FIRST_CLICK(CIRTable, NSTableView)

// The color of a layer in the list.
@interface CIRSwatch : NSView
@property(nonatomic) NSColor *color;
@end
@implementation CIRSwatch
- (void)drawRect:(NSRect)rect {
    NSBezierPath *path = [NSBezierPath bezierPathWithRoundedRect:NSInsetRect(self.bounds, 0.5, 0.5) xRadius:2.5 yRadius:2.5];
    [self.color setFill];
    [path fill];
    [[NSColor.labelColor colorWithAlphaComponent:0.25] setStroke];
    [path stroke];
}
@end

// The chosen symbol. The system's own look is hard to see in a panel that isn't active.
@interface CIRRow : NSTableRowView
@end
@implementation CIRRow
- (void)drawSelectionInRect:(NSRect)rect {
    [[NSColor.controlAccentColor colorWithAlphaComponent:0.35] setFill];
    [[NSBezierPath bezierPathWithRoundedRect:NSInsetRect(self.bounds, 4, 0) xRadius:4 yRadius:4] fill];
}
- (NSBackgroundStyle)interiorBackgroundStyle { return NSBackgroundStyleNormal; }
@end

static const CGFloat kListWidth = 184, kTop = 34;

@implementation CIRViewerView {
    MTKView *_metalView;
    NSImageView *_imageView;  // without a graphics card
    CIREventView *_eventView;
    NSVisualEffectView *_bar, *_side;
    CIRSegments *_faces;
    CIRButton *_listButton;
    CIRTable *_table;
    NSLayoutConstraint *_listHeight;
    NSTextField *_info, *_note, *_message;
    NSProgressIndicator *_spinner;
    id<MTLCommandQueue> _queue;
    CIRRenderer *_renderer;
    CIRLoadedDocument *_document;
    NSUInteger _item;  // chosen last; its drawing may still be on the way
    CIRLoadedDrawing *_drawing;
    CIRCamera *_camera;
    std::vector<char> _visible;       // for each layer; not vector<bool>, it is passed on
    std::vector<size_t> _rows;        // the layers in the list
    BOOL _listHidden, _imageNeeded;
    BOOL _loading, _suspended;
    NSURL *_url;
    std::shared_ptr<std::atomic<bool>> _stop;
}

- (instancetype)initWithFrame:(NSRect)frame {
    if ((self = [super initWithFrame:frame])) [self setUp];
    return self;
}
- (instancetype)initWithCoder:(NSCoder *)coder {
    if ((self = [super initWithCoder:coder])) [self setUp];
    return self;
}

static NSVisualEffectView *panel(NSView *content) {
    NSVisualEffectView *v = [[NSVisualEffectView alloc] initWithFrame:NSZeroRect];
    v.material = NSVisualEffectMaterialPopover;
    v.blendingMode = NSVisualEffectBlendingModeWithinWindow;
    v.state = NSVisualEffectStateActive;
    v.wantsLayer = YES;
    v.layer.cornerRadius = 8;
    v.layer.masksToBounds = YES;
    v.hidden = YES;
    content.translatesAutoresizingMaskIntoConstraints = NO;
    [v addSubview:content];
    [NSLayoutConstraint activateConstraints:@[
        [content.leadingAnchor constraintEqualToAnchor:v.leadingAnchor], [content.trailingAnchor constraintEqualToAnchor:v.trailingAnchor],
        [content.topAnchor constraintEqualToAnchor:v.topAnchor], [content.bottomAnchor constraintEqualToAnchor:v.bottomAnchor]
    ]];
    return v;
}

- (void)setUp {
    _usesGraphicsCard = YES;
    _camera = circuit_camera_new();
    self.wantsLayer = YES;

    _eventView = [[CIREventView alloc] initWithFrame:self.bounds];
    _eventView.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
    _eventView.viewer = self;
    [self addSubview:_eventView];

    _message = [NSTextField wrappingLabelWithString:@""];
    _message.alignment = NSTextAlignmentCenter;
    _message.textColor = NSColor.secondaryLabelColor;
    _message.selectable = NO;
    _spinner = [[NSProgressIndicator alloc] initWithFrame:NSZeroRect];
    _spinner.style = NSProgressIndicatorStyleSpinning;
    _spinner.displayedWhenStopped = NO;
    NSTextField * (^label)(void) = ^{
        NSTextField *t = [NSTextField labelWithString:@""];
        t.font = [NSFont monospacedDigitSystemFontOfSize:11 weight:NSFontWeightRegular];
        t.textColor = NSColor.secondaryLabelColor;
        t.lineBreakMode = NSLineBreakByTruncatingTail;
        [t setContentCompressionResistancePriority:NSLayoutPriorityDefaultLow forOrientation:NSLayoutConstraintOrientationHorizontal];
        return t;
    };
    _info = label();
    _note = label();
    [self setUpBar];
    [self setUpList];

    for (NSView *v in @[ _message, _spinner, _info, _note, _side, _bar ]) {
        v.translatesAutoresizingMaskIntoConstraints = NO;
        [self addSubview:v];
    }
    _listHeight = [_side.heightAnchor constraintEqualToConstant:100];
    _listHeight.priority = NSLayoutPriorityDefaultHigh;
    [NSLayoutConstraint activateConstraints:@[
        [_message.centerXAnchor constraintEqualToAnchor:self.centerXAnchor],
        [_message.centerYAnchor constraintEqualToAnchor:self.centerYAnchor],
        [_message.widthAnchor constraintLessThanOrEqualToAnchor:self.widthAnchor constant:-40],
        [_spinner.centerXAnchor constraintEqualToAnchor:self.centerXAnchor],
        [_spinner.centerYAnchor constraintEqualToAnchor:self.centerYAnchor],
        [_info.leadingAnchor constraintEqualToAnchor:self.leadingAnchor constant:12],
        [_info.trailingAnchor constraintLessThanOrEqualToAnchor:self.trailingAnchor constant:-12],
        [_info.topAnchor constraintEqualToAnchor:self.topAnchor constant:10],
        [_note.leadingAnchor constraintEqualToAnchor:self.leadingAnchor constant:12],
        [_note.trailingAnchor constraintLessThanOrEqualToAnchor:_bar.leadingAnchor constant:-12],
        [_note.bottomAnchor constraintEqualToAnchor:self.bottomAnchor constant:-20],
        [_side.leadingAnchor constraintEqualToAnchor:self.leadingAnchor constant:12],
        [_side.topAnchor constraintEqualToAnchor:self.topAnchor constant:kTop],
        [_side.widthAnchor constraintEqualToConstant:kListWidth],
        [_side.bottomAnchor constraintLessThanOrEqualToAnchor:self.bottomAnchor constant:-50],
        _listHeight,
        [_bar.centerXAnchor constraintEqualToAnchor:self.centerXAnchor],
        [_bar.bottomAnchor constraintEqualToAnchor:self.bottomAnchor constant:-12],
    ]];
    [self updateLayoutForSize];
}

- (void)setUpBar {
    CIRButton * (^button)(NSString *, NSString *, SEL) = ^(NSString *title, NSString *help, SEL action) {
        CIRButton *b = [CIRButton buttonWithTitle:title target:self action:action];
        b.toolTip = help;
        [b setAccessibilityLabel:help];
        return b;
    };
    _listButton = button(@"", @"", @selector(toggleList:));
    _faces = [CIRSegments segmentedControlWithLabels:@[ CIRText(@"Front", @"Ön"), CIRText(@"Back", @"Arka") ]
                                        trackingMode:NSSegmentSwitchTrackingSelectOne
                                              target:self
                                              action:@selector(chooseFace:)];
    _faces.selectedSegment = 0;
    _faces.toolTip = CIRText(@"The side that you look at", @"Bakılan yüz");
    [_faces setAccessibilityLabel:_faces.toolTip];
    NSStackView *stack = [NSStackView stackViewWithViews:@[
        _listButton, _faces, button(@"−", CIRText(@"Zoom out", @"Uzaklaştır"), @selector(zoomOut:)),
        button(@"+", CIRText(@"Zoom in", @"Yakınlaştır"), @selector(zoomIn:)),
        button(CIRText(@"Fit", @"Sığdır"), CIRText(@"Show everything", @"Hepsini göster"), @selector(fitAction:))
    ]];
    stack.spacing = 6;
    stack.edgeInsets = NSEdgeInsetsMake(6, 8, 6, 8);
    for (NSControl *c in stack.arrangedSubviews) c.controlSize = NSControlSizeSmall;
    _bar = panel(stack);
}

- (void)setUpList {
    _table = [[CIRTable alloc] initWithFrame:NSMakeRect(0, 0, kListWidth, 100)];
    NSTableColumn *column = [[NSTableColumn alloc] initWithIdentifier:@"name"];
    column.width = kListWidth;
    column.resizingMask = NSTableColumnAutoresizingMask;
    [_table addTableColumn:column];
    if (@available(macOS 11, *)) _table.style = NSTableViewStylePlain;
    _table.headerView = nil;
    _table.backgroundColor = NSColor.clearColor;
    _table.intercellSpacing = NSMakeSize(0, 0);
    _table.rowHeight = 20;
    _table.columnAutoresizingStyle = NSTableViewUniformColumnAutoresizingStyle;
    _table.allowsEmptySelection = YES;
    _table.dataSource = self;
    _table.delegate = self;
    NSScrollView *scroll = [[NSScrollView alloc] initWithFrame:NSMakeRect(0, 0, kListWidth, 100)];
    scroll.documentView = _table;
    scroll.drawsBackground = NO;
    scroll.hasVerticalScroller = YES;
    scroll.scrollerStyle = NSScrollerStyleOverlay;
    scroll.automaticallyAdjustsContentInsets = NO;
    scroll.contentInsets = NSEdgeInsetsMake(5, 0, 5, 0);
    _side = panel(scroll);
}

- (void)dealloc {
    if (_stop) *_stop = true;
    circuit_camera_free(_camera);
}

#pragma mark Loading

- (void)cancel {
    if (_stop) *_stop = true;
    _stop = nullptr;
}

- (void)suspend {
    if (!_loading) return;
    [self cancel];
    _suspended = YES;
}
- (void)resume {
    if (!_suspended) return;
    _suspended = NO;
    if (_document) [self showItem:_item];
    else [self loadURL:_url completion:nil];
}

- (void)loadURL:(NSURL *)url completion:(void (^)(NSError *))completion {
    _url = url;
    _document = nil;
    _item = 0;
    _drawing = nil;  // also keeps the bar and the list away
    _renderer = nil;
    _message.stringValue = _info.stringValue = _note.stringValue = @"";
    _metalView.hidden = _imageView.hidden = YES;
    _listHidden = NO;
    [self updateLayoutForSize];
    [_spinner startAnimation:nil];
    [self runLoad:^CIRLoadedDocument *(BOOL (^cancelled)(void), NSError **error) {
        return [CIRLoadedDocument documentWithContentsOfURL:url cancelled:cancelled error:error];
    } item:0 completion:completion];
}

- (void)showItem:(NSUInteger)index {
    _item = index;
    CIRLoadedDocument *document = _document;
    [self runLoad:^CIRLoadedDocument *(BOOL (^cancelled)(void), NSError **error) { return document; } item:index completion:nil];
}

- (void)runLoad:(CIRLoadedDocument * (^)(BOOL (^)(void), NSError **))open item:(NSUInteger)index completion:(void (^)(NSError *))completion {
    [self cancel];
    _loading = YES;
    _suspended = NO;
    auto stop = std::make_shared<std::atomic<bool>>(false);
    _stop = stop;
    id<MTLDevice> device = _usesGraphicsCard ? (_metalView.device ?: MTLCreateSystemDefaultDevice()) : nil;
    __weak CIRViewerView *weakSelf = self;
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
        NSError *error = nil;
        BOOL (^cancelled)(void) = ^{ return (BOOL)stop->load(); };
        CIRLoadedDocument *document = open(cancelled, &error);
        CIRLoadedDrawing *drawing = [document drawItem:index cancelled:cancelled error:&error];
        CIRRenderer *renderer = drawing && device ? [[CIRRenderer alloc] initWithDrawing:drawing device:device] : nil;
        dispatch_async(dispatch_get_main_queue(), ^{
            CIRViewerView *view = weakSelf;
            if (!view || *stop) return;
            view->_loading = NO;
            [view->_spinner stopAnimation:nil];
            if (drawing) [view showDrawing:drawing of:document item:index renderer:renderer device:device];
            else [view showProblem:error of:document];
            if (completion) completion(error);
        });
    });
}

// For a file that was just opened.
- (void)prepareListForItem:(NSUInteger)index {
    _faces.selectedSegment = 0;
    BOOL library = _document.kind == CIRLibrary;
    _listButton.title = library ? CIRText(@"Symbols", @"Semboller") : CIRText(@"Layers", @"Katmanlar");
    _listButton.toolTip = library ? CIRText(@"Show or hide the list of symbols", @"Sembol listesini göster veya gizle")
                                  : CIRText(@"Show or hide the list of layers", @"Katman listesini göster veya gizle");
    [_listButton setAccessibilityLabel:_listButton.toolTip];
    _table.selectionHighlightStyle = library ? NSTableViewSelectionHighlightStyleRegular : NSTableViewSelectionHighlightStyleNone;
    [_table reloadData];
    [_table scrollRowToVisible:0];
    if (library) [_table selectRowIndexes:[NSIndexSet indexSetWithIndex:index] byExtendingSelection:NO];
}

- (void)showProblem:(NSError *)error of:(CIRLoadedDocument *)document {
    _drawing = nil;
    _metalView.hidden = _imageView.hidden = YES;
    _info.stringValue = _note.stringValue = @"";
    _message.stringValue = error.localizedDescription ?: @"";
    // Another symbol of the library can still be fine.
    if (document.kind == CIRLibrary && !_document) {
        _document = document;
        [self prepareListForItem:_item];
    }
    [self updateLayoutForSize];
}

- (void)showDrawing:(CIRLoadedDrawing *)drawing
                 of:(CIRLoadedDocument *)document
               item:(NSUInteger)index
           renderer:(CIRRenderer *)renderer
             device:(id<MTLDevice>)device {
    BOOL sameFile = document == _document;
    _document = document;
    _drawing = drawing;
    _renderer = renderer;
    _message.stringValue = @"";
    if (renderer && !_metalView) {
        _queue = [device newCommandQueue];
        _metalView = [[MTKView alloc] initWithFrame:self.bounds device:device];
        _metalView.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
        _metalView.colorPixelFormat = CIRColorFormat;
        _metalView.depthStencilPixelFormat = CIRStencilFormat;
        _metalView.sampleCount = CIRSampleCount;
        CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
        _metalView.colorspace = space;
        CGColorSpaceRelease(space);
        _metalView.paused = YES;
        _metalView.enableSetNeedsDisplay = YES;
        _metalView.delegate = self;
        [self addSubview:_metalView positioned:NSWindowBelow relativeTo:_eventView];
    }
    if (!renderer && !_imageView) {
        _imageView = [[NSImageView alloc] initWithFrame:self.bounds];
        _imageView.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
        _imageView.imageScaling = NSImageScaleAxesIndependently;
        [self addSubview:_imageView positioned:NSWindowBelow relativeTo:_eventView];
    }
    _metalView.hidden = !renderer;
    _imageView.hidden = renderer != nil;

    CIRView v = drawing.view;
    _visible.assign(v.layerCount, 1);
    _rows.clear();
    std::vector<size_t> others;  // holes, vias and so on come after the layers of the file
    for (size_t i = 0; i < v.layerCount; ++i) {
        CIRLayer layer;
        circuit_drawing_layer(drawing.handle, i, &layer);
        _visible[i] = layer.visible;
        if (layer.listed) (strchr(layer.name, '.') ? _rows : others).push_back(i);
    }
    _rows.insert(_rows.end(), others.begin(), others.end());
    _info.stringValue = drawing.summary;
    _info.toolTip = [document descriptionOfItem:index];
    _note.stringValue = _note.toolTip = drawing.note;
    _faces.hidden = !v.twoSided;
    if (!sameFile) {
        [self prepareListForItem:index];
    } else if (document.kind != CIRLibrary) {
        [_table reloadData];
    }
    circuit_camera_set_mirrored(_camera, v.twoSided && _faces.selectedSegment == 1);
    [self updateLayoutForSize];
    circuit_camera_set_drawing(_camera, drawing.handle);
    [self updateColors];
#ifdef CIR_SELF_TEST
    [self performSelector:@selector(testEvents) withObject:nil afterDelay:1];
#endif
#ifdef CIR_DIAGNOSTICS
    for (NSNumber *delay in @[ @0.8, @3, @6 ]) [self performSelector:@selector(writeDiagnostics) withObject:nil afterDelay:delay.doubleValue];
#endif
}

#pragma mark List

- (BOOL)listsSymbols { return _document.kind == CIRLibrary; }
- (NSInteger)rowCount { return [self listsSymbols] ? (NSInteger)_document.itemCount : (NSInteger)_rows.size(); }
- (NSInteger)numberOfRowsInTableView:(NSTableView *)table { return self.rowCount; }

- (NSTableRowView *)tableView:(NSTableView *)table rowViewForRow:(NSInteger)row { return [[CIRRow alloc] initWithFrame:NSZeroRect]; }
- (NSView *)tableView:(NSTableView *)table viewForTableColumn:(NSTableColumn *)column row:(NSInteger)row {
    if (row < 0 || row >= self.rowCount) return nil;
    if ([self listsSymbols]) {
        NSTableCellView *cell = [table makeViewWithIdentifier:@"symbol" owner:nil];
        if (!cell) {
            cell = [[NSTableCellView alloc] initWithFrame:NSMakeRect(0, 0, kListWidth, 20)];
            cell.identifier = @"symbol";
            NSTextField *text = [NSTextField labelWithString:@""];
            text.frame = NSMakeRect(8, 2, kListWidth - 16, 16);
            text.autoresizingMask = NSViewWidthSizable;
            text.font = [NSFont systemFontOfSize:11];
            text.lineBreakMode = NSLineBreakByTruncatingTail;
            [cell addSubview:text];
            cell.textField = text;
        }
        cell.textField.stringValue = [_document nameOfItem:(NSUInteger)row];
        NSString *about = [_document descriptionOfItem:(NSUInteger)row];
        cell.toolTip = about.length ? [NSString stringWithFormat:@"%@\n%@", cell.textField.stringValue, about] : cell.textField.stringValue;
        return cell;
    }
    CIRLayer layer;
    circuit_drawing_layer(_drawing.handle, _rows[(size_t)row], &layer);
    NSView *cell = [table makeViewWithIdentifier:@"layer" owner:nil];
    if (!cell) {
        cell = [[NSView alloc] initWithFrame:NSMakeRect(0, 0, kListWidth, 20)];
        cell.identifier = @"layer";
        CIRSwatch *swatch = [[CIRSwatch alloc] initWithFrame:NSMakeRect(8, 4, 12, 12)];
        CIRButton *check = [CIRButton checkboxWithTitle:@"" target:self action:@selector(toggleLayer:)];
        check.controlSize = NSControlSizeSmall;
        check.font = [NSFont systemFontOfSize:11];
        check.lineBreakMode = NSLineBreakByTruncatingTail;
        check.frame = NSMakeRect(25, 1, kListWidth - 31, 18);
        check.autoresizingMask = NSViewWidthSizable;
        cell.subviews = @[ swatch, check ];
    }
    const uint8_t *c = self.isDark ? layer.dark : layer.light;
    ((CIRSwatch *)cell.subviews[0]).color = [NSColor colorWithSRGBRed:c[0] / 255.0 green:c[1] / 255.0 blue:c[2] / 255.0 alpha:1];
    cell.subviews[0].needsDisplay = YES;
    NSButton *check = cell.subviews[1];
    check.title = @(layer.name);
    check.tag = row;
    check.state = _visible[_rows[(size_t)row]] ? NSControlStateValueOn : NSControlStateValueOff;
    check.toolTip = CIRText(@"Option-click to see this layer alone", @"Yalnız bu katmanı görmek için Option ile tıklayın");
    return cell;
}

- (void)toggleLayer:(NSButton *)sender {
    BOOL only = (NSApp.currentEvent.modifierFlags & NSEventModifierFlagOption) != 0;
    [self setRow:sender.tag visible:sender.state == NSControlStateValueOn only:only];
}
- (void)setRow:(NSInteger)row visible:(BOOL)visible only:(BOOL)only {
    if (row < 0 || (size_t)row >= _rows.size() || [self listsSymbols]) return;
    if (only) {
        // A second time brings all of them back.
        bool alone = true;
        for (size_t i = 0; i < _rows.size(); ++i) alone = alone && (_visible[_rows[i]] != 0) == ((NSInteger)i == row);
        // The click itself has already changed the check mark, but not _visible.
        for (size_t i = 0; i < _rows.size(); ++i) _visible[_rows[i]] = alone || (NSInteger)i == row;
        [_table reloadData];
    } else {
        _visible[_rows[(size_t)row]] = visible;
    }
    [self redraw];
}
- (BOOL)rowIsVisible:(NSInteger)row { return _visible[_rows[(size_t)row]]; }

- (BOOL)tableView:(NSTableView *)table shouldSelectRow:(NSInteger)row { return [self listsSymbols]; }
- (void)tableViewSelectionDidChange:(NSNotification *)notification {
    NSInteger row = _table.selectedRow;
    if (![self listsSymbols] || row < 0 || (NSUInteger)row == _item) return;
    [self showItem:(NSUInteger)row];
}
- (void)selectRow:(NSInteger)row { [_table selectRowIndexes:[NSIndexSet indexSetWithIndex:(NSUInteger)row] byExtendingSelection:NO]; }
- (NSString *)selectedName { return _table.selectedRow >= 0 ? [_document nameOfItem:(NSUInteger)_table.selectedRow] : @""; }

- (void)toggleList:(id)sender {
    _listHidden = !_listHidden;
    [self updateLayoutForSize];
}

#pragma mark Camera

- (void)redraw {
    if (_renderer) {
        _metalView.needsDisplay = YES;
    } else if (_drawing && !_imageNeeded) {
        _imageNeeded = YES;  // one picture for all events that are waiting
        dispatch_async(dispatch_get_main_queue(), ^{
            self->_imageNeeded = NO;
            [self drawImage];
        });
    }
}
- (void)drawImage {
    NSSize size = self.bounds.size;
    if (!_drawing || _renderer || size.width < 1 || size.height < 1) return;
    id image = CFBridgingRelease([self newSnapshot]);
    if (image) _imageView.image = [[NSImage alloc] initWithCGImage:(__bridge CGImageRef)image size:size];
}

- (void)moveBy:(NSPoint)d {
    circuit_camera_pan(_camera, d.x, d.y);
    [self redraw];
}
- (void)zoomBy:(double)factor at:(NSPoint)p {
    circuit_camera_zoom(_camera, factor, p.x, p.y);
    [self redraw];
}
- (void)fit {
    circuit_camera_fit(_camera);
    [self redraw];
}
- (void)zoomIn:(id)sender { [self zoomBy:1.4 at:NSZeroPoint]; }
- (void)zoomOut:(id)sender { [self zoomBy:1 / 1.4 at:NSZeroPoint]; }
- (void)fitAction:(id)sender { [self fit]; }
- (void)chooseFace:(id)sender {
    circuit_camera_set_mirrored(_camera, _faces.selectedSegment == 1);
    [self redraw];
}
- (void)showBack:(BOOL)back {
    _faces.selectedSegment = back ? 1 : 0;
    [self chooseFace:nil];
}

- (void)updateLayoutForSize {
    NSSize size = self.bounds.size;
    // In a Finder column there is only room for the drawing.
    BOOL roomy = size.width >= 260 && size.height >= 160, wide = size.width >= 480 && size.height >= 240;
    NSInteger rows = self.rowCount;
    BOOL list = wide && rows > 1 && !_listHidden && (_drawing || [self listsSymbols]);
    _side.hidden = !list;
    _listHeight.constant = MIN(rows, 100) * _table.rowHeight + 10;
    _listButton.hidden = !wide || rows <= 1;
    _bar.hidden = !_drawing || !roomy;
    _info.hidden = !roomy;
    _note.hidden = !wide;
    double left = list ? kListWidth + 12 : 0;
    circuit_camera_set_view(_camera, size.width, size.height, left, 0, roomy ? kTop - 8 : 0, roomy ? 48 : 0);
    [self redraw];
}
- (void)setFrameSize:(NSSize)size {
    [super setFrameSize:size];
    if (_camera) [self updateLayoutForSize];
}
- (BOOL)isDark {
    return [[self.effectiveAppearance bestMatchFromAppearancesWithNames:@[ NSAppearanceNameAqua, NSAppearanceNameDarkAqua ]]
        isEqual:NSAppearanceNameDarkAqua];
}
- (void)updateColors {
    if (_drawing) {
        MTLClearColor c = [CIRRenderer backgroundOf:_drawing dark:self.isDark];
        _metalView.clearColor = c;
        self.layer.backgroundColor = [NSColor colorWithSRGBRed:c.red green:c.green blue:c.blue alpha:1].CGColor;
    }
    [self redraw];
}
- (void)viewDidChangeEffectiveAppearance {
    [super viewDidChangeEffectiveAppearance];
    if (![self listsSymbols]) [_table reloadData];
    [self updateColors];
}
- (void)viewDidChangeBackingProperties {
    [super viewDidChangeBackingProperties];
    [self redraw];
}
- (BOOL)mouseDownCanMoveWindow { return NO; }

#pragma mark Drawing

- (CIRCameraState)state {
    CIRCameraState s;
    circuit_camera_state(_camera, &s);
    return s;
}
- (const bool *)visibleLayers {
    static_assert(sizeof(bool) == 1, "");
    return reinterpret_cast<const bool *>(_visible.data());
}
- (void)mtkView:(MTKView *)view drawableSizeWillChange:(CGSize)size {}
- (void)drawInMTKView:(MTKView *)view {
    MTLRenderPassDescriptor *pass = view.currentRenderPassDescriptor;
    id<CAMetalDrawable> drawable = view.currentDrawable;
    if (!_renderer || !pass || !drawable || view.bounds.size.width < 1) return;
    pass.stencilAttachment.clearStencil = 0;
    [_renderer drawInPass:pass queue:_queue camera:[self state] size:view.drawableSize scale:view.drawableSize.width / view.bounds.size.width
                     dark:self.isDark visible:[self visibleLayers] present:drawable];
}

#pragma mark Tests

- (NSView *)eventView { return _eventView; }
- (NSString *)infoText { return _info.stringValue; }
- (NSString *)messageText { return _message.stringValue; }
- (NSDictionary *)cameraState {
    CIRCameraState s = [self state];
    return @{@"x" : @(s.center[0]), @"y" : @(s.center[1]), @"scale" : @(s.scale), @"magnification" : @(s.magnification), @"mirrored" : @(s.mirrored)};
}
- (CGImageRef)newSnapshot {
    if (!_drawing) return nil;
    CGFloat scale = self.window ? self.window.backingScaleFactor : 2;
    NSSize size = self.bounds.size;
    CGSize pixels = CGSizeMake(floor(size.width * scale), floor(size.height * scale));
    if (_renderer)
        return [_renderer newImageWithQueue:_queue camera:[self state] size:pixels scale:scale dark:self.isDark visible:[self visibleLayers]];
    return CIRNewImage(_drawing, _camera, (uint32_t)pixels.width, (uint32_t)pixels.height, scale, self.isDark, [self visibleLayers]);
}

#ifdef CIR_DIAGNOSTICS
// Only in test builds: writes what the extension shows to the system log, which
// tests/verify_quicklook.py reads.
static os_log_t diagnosticsLog(void) {
    static os_log_t log = os_log_create("io.github.furkansariboga.CircuitQuickLook", "diagnostics");
    return log;
}
- (void)writeDiagnostics {
    static int count = 0;
    ++count;
    os_log_t log = diagnosticsLog();
    NSMutableDictionary *values = [self.cameraState mutableCopy];
    values[@"metal"] = @(_renderer != nil);
    values[@"rows"] = @(self.rowCount);
    values[@"list"] = @(!_side.hidden);
    NSData *state = [NSJSONSerialization dataWithJSONObject:values options:0 error:nil];
    os_log(log, "state %d %{public}@", count, [[NSString alloc] initWithData:state encoding:NSUTF8StringEncoding]);
    id full = CFBridgingRelease([self newSnapshot]);
    NSBitmapImageRep *small = [[NSBitmapImageRep alloc] initWithBitmapDataPlanes:nullptr pixelsWide:800 pixelsHigh:600 bitsPerSample:8 samplesPerPixel:4
                                                                        hasAlpha:YES isPlanar:NO colorSpaceName:NSDeviceRGBColorSpace bytesPerRow:0 bitsPerPixel:0];
    [NSGraphicsContext saveGraphicsState];
    NSGraphicsContext.currentContext = [NSGraphicsContext graphicsContextWithBitmapImageRep:small];
    if (full) CGContextDrawImage(NSGraphicsContext.currentContext.CGContext, CGRectMake(0, 0, 800, 600), (__bridge CGImageRef)full);
    // The bar and the list, over the drawing.
    for (NSView *v in @[ _info, _note, _side, _bar ]) {
        if (v.hidden) continue;
        NSBitmapImageRep *part = [v bitmapImageRepForCachingDisplayInRect:v.bounds];
        [v cacheDisplayInRect:v.bounds toBitmapImageRep:part];
        CGFloat x = 800 / self.bounds.size.width, y = 600 / self.bounds.size.height;
        [part drawInRect:NSMakeRect(v.frame.origin.x * x, v.frame.origin.y * y, v.frame.size.width * x, v.frame.size.height * y)];
    }
    [NSGraphicsContext restoreGraphicsState];
    NSString *text = [[small representationUsingType:NSBitmapImageFileTypeJPEG properties:@{NSImageCompressionFactor : @0.6}] base64EncodedStringWithOptions:0];
    for (NSUInteger i = 0; i * 800 < text.length; ++i)
        os_log(log, "image %d %lu %{public}@", count, (unsigned long)i, [text substringWithRange:NSMakeRange(i * 800, MIN(800ul, text.length - i * 800))]);
}
#endif
#ifdef CIR_SELF_TEST
// Quick Look forwards no synthetic events to an extension, so the test build
// sends them itself, through its real window and the normal search for the view.
- (void)testEvents {
    static BOOL done;
    if (done) return;
    done = YES;
    os_log_t log = diagnosticsLog();
    NSWindow *window = self.window;
    NSPoint center = [self convertPoint:NSMakePoint(NSMidX(self.bounds) + 60, NSMidY(self.bounds)) toView:nil];
    void (^mouse)(NSEventType, int, int, NSEventModifierFlags) = ^(NSEventType type, int i, int clicks, NSEventModifierFlags flags) {
        [window sendEvent:[NSEvent mouseEventWithType:type location:NSMakePoint(center.x + i * 12, center.y + i * 5) modifierFlags:flags
                                            timestamp:NSProcessInfo.processInfo.systemUptime windowNumber:window.windowNumber
                                              context:nil eventNumber:i clickCount:clicks pressure:1]];
    };
    void (^drag)(NSEventType, NSEventType, NSEventType, NSEventModifierFlags) = ^(NSEventType down, NSEventType move, NSEventType up, NSEventModifierFlags flags) {
        mouse(down, 0, 1, flags);
        for (int i = 1; i <= 8; ++i) mouse(move, i, 1, flags);
        mouse(up, 8, 1, flags);
    };
    void (^scroll)(bool, int, int) = ^(bool trackpad, int dx, int dy) {
        for (int i = 0; i < 4; ++i) {
            CGEventRef e = CGEventCreateScrollWheelEvent(nullptr, trackpad ? kCGScrollEventUnitPixel : kCGScrollEventUnitLine, 2, dy, dx);
            if (trackpad) {
                CGEventSetIntegerValueField(e, kCGScrollWheelEventIsContinuous, 1);
                CGEventSetIntegerValueField(e, kCGScrollWheelEventScrollPhase, i == 0 ? 1 : i == 3 ? 4 : 2);
            }
            [[window.contentView hitTest:[window.contentView.superview convertPoint:center fromView:nil]] scrollWheel:[NSEvent eventWithCGEvent:e]];
            CFRelease(e);
        }
    };
    NSArray *steps = @[
        @[ @"moved by a drag", ^{ drag(NSEventTypeLeftMouseDown, NSEventTypeLeftMouseDragged, NSEventTypeLeftMouseUp, 0); } ],
        @[ @"moved by a right-drag", ^{ drag(NSEventTypeRightMouseDown, NSEventTypeRightMouseDragged, NSEventTypeRightMouseUp, 0); } ],
        @[ @"zoomed by an option-drag", ^{ drag(NSEventTypeLeftMouseDown, NSEventTypeLeftMouseDragged, NSEventTypeLeftMouseUp, NSEventModifierFlagOption); } ],
        @[ @"zoomed by a wheel", ^{ scroll(false, 0, 2); } ],
        @[ @"moved by two fingers", ^{ scroll(true, -15, 10); } ],
        @[ @"reset by a double-click", ^{ mouse(NSEventTypeLeftMouseDown, 0, 2, 0); mouse(NSEventTypeLeftMouseUp, 0, 2, 0); } ]
    ];
    for (NSUInteger i = 0; i < steps.count; ++i)
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(i * 0.5 * NSEC_PER_SEC)), dispatch_get_main_queue(), ^{
            ((void (^)(void))steps[i][1])();
        });
    // A click after a scroll arrives late, so the last step gets more time.
    for (NSUInteger i = 0; i < steps.count; ++i)
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)((i * 0.5 + (i + 1 < steps.count ? 0.3 : 2.2)) * NSEC_PER_SEC)), dispatch_get_main_queue(), ^{
            NSData *state = [NSJSONSerialization dataWithJSONObject:self.cameraState options:0 error:nil];
            os_log(log, "step %{public}@ %{public}@", [steps[i][0] stringByReplacingOccurrencesOfString:@" " withString:@"_"],
                   [[NSString alloc] initWithData:state encoding:NSUTF8StringEncoding]);
        });
}
#endif

@end
