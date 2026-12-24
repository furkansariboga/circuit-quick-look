// The host app. macOS finds the Quick Look extensions inside of it. It also
// opens files in a window, and shows whether the extensions are active.
#import <Cocoa/Cocoa.h>

#import "CIRText.h"
#import "CIRViewerView.h"

static NSString *const kPreviewExtension = @"io.github.furkansariboga.CircuitQuickLook.Preview";

// Runs pluginkit, the only interface to the extension settings.
static NSString *pluginkit(NSArray<NSString *> *arguments) {
    NSTask *task = [[NSTask alloc] init];
    task.executableURL = [NSURL fileURLWithPath:@"/usr/bin/pluginkit"];
    task.arguments = arguments;
    NSPipe *pipe = [NSPipe pipe];
    task.standardOutput = pipe;
    task.standardError = [NSFileHandle fileHandleWithNullDevice];
    if (![task launchAndReturnError:nil]) return @"";
    NSData *data = [pipe.fileHandleForReading readDataToEndOfFile];
    [task waitUntilExit];
    return [[[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding]
        stringByTrimmingCharactersInSet:NSCharacterSet.newlineCharacterSet];
}

static NSString *independent(void) {
    return CIRText(@"This is an independent project. It is not affiliated with or endorsed by KiCad.",
                   @"Bu bağımsız bir projedir. KiCad ile bağlantılı değildir ve KiCad tarafından onaylanmamıştır.");
}

@interface AppDelegate : NSObject <NSApplicationDelegate, NSWindowDelegate>
@end

@implementation AppDelegate {
    NSWindow *_welcome;
    NSTextField *_status;
    NSMutableSet<NSWindow *> *_windows;
}

- (void)applicationDidFinishLaunching:(NSNotification *)notification {
    if (_windows.count == 0) [self showWelcome:nil];
}
- (BOOL)applicationShouldHandleReopen:(NSApplication *)app hasVisibleWindows:(BOOL)visible {
    for (NSWindow *window in app.windows)
        if (window.miniaturized) return YES;  // brings it back
    if (!visible) [self showWelcome:nil];
    return NO;
}
- (BOOL)applicationShouldTerminateAfterLastWindowClosed:(NSApplication *)app { return YES; }
- (void)applicationDidBecomeActive:(NSNotification *)notification { [self updateStatus]; }

#pragma mark Files

- (void)application:(NSApplication *)app openURLs:(NSArray<NSURL *> *)urls {
    for (NSURL *url in urls) [self openFile:url];
}

- (void)openFile:(NSURL *)url {
    if (!_windows) _windows = [NSMutableSet set];
    NSWindow *window = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 900, 640)
                                                   styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable |
                                                             NSWindowStyleMaskMiniaturizable | NSWindowStyleMaskResizable
                                                     backing:NSBackingStoreBuffered
                                                       defer:NO];
    window.releasedWhenClosed = NO;
    window.delegate = self;
    window.title = url.lastPathComponent;
    window.representedURL = url;
    window.minSize = NSMakeSize(320, 240);
    CIRViewerView *viewer = [[CIRViewerView alloc] initWithFrame:NSMakeRect(0, 0, 900, 640)];
    window.contentView = viewer;
    [window center];
    [window makeKeyAndOrderFront:nil];
    [_windows addObject:window];
    [viewer loadURL:url completion:nil];
    [NSDocumentController.sharedDocumentController noteNewRecentDocumentURL:url];
}

- (void)windowWillClose:(NSNotification *)notification {
    NSWindow *window = notification.object;
    if ([window.contentView isKindOfClass:CIRViewerView.class]) [(CIRViewerView *)window.contentView cancel];
    [_windows removeObject:window];
}

- (void)openDocument:(id)sender {
    NSOpenPanel *panel = [NSOpenPanel openPanel];
    panel.allowsMultipleSelection = YES;
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"  // the replacement needs macOS 11
    panel.allowedFileTypes = @[ @"kicad_pcb", @"kicad_sch", @"kicad_mod", @"kicad_sym" ];
#pragma clang diagnostic pop
    if ([panel runModal] == NSModalResponseOK)
        for (NSURL *url in panel.URLs) [self openFile:url];
}

#pragma mark Welcome window

- (void)showWelcome:(id)sender {
    if (!_welcome) [self makeWelcome];
    [self updateStatus];
    [_welcome makeKeyAndOrderFront:nil];
}

- (void)makeWelcome {
    NSTextField * (^text)(NSString *) = ^(NSString *s) {
        NSTextField *t = [NSTextField wrappingLabelWithString:s];
        t.selectable = NO;
        t.preferredMaxLayoutWidth = 440;
        return t;
    };
    NSTextField *title = [NSTextField labelWithString:@"Circuit Quick Look"];
    title.font = [NSFont boldSystemFontOfSize:20];
    _status = text(@"");
    NSTextField *help = text(CIRText(@"Select a KiCad file in Finder and press Space.\n\n"
                                      "Move: drag, or two fingers on a trackpad\n"
                                      "Zoom: pinch, scroll wheel, or Option-drag\n"
                                      "Show everything: double-click\n"
                                      "See one layer alone: Option-click it in the list",
                                     @"Finder'da bir KiCad dosyası seçin ve boşluk tuşuna basın.\n\n"
                                      "Taşıma: sürükleyin veya trackpad'de iki parmağınızı kaydırın\n"
                                      "Yakınlaştırma: iki parmağınızı açıp kapatın, tekerleği çevirin veya Option ile sürükleyin\n"
                                      "Hepsini gösterme: çift tıklayın\n"
                                      "Tek katmanı görme: listede Option ile tıklayın"));
    NSTextField *note = text(independent());
    note.font = [NSFont systemFontOfSize:NSFont.smallSystemFontSize];
    note.textColor = NSColor.secondaryLabelColor;
    NSButton *settings = [NSButton buttonWithTitle:CIRText(@"Extension Settings…", @"Eklenti Ayarları…") target:self action:@selector(openSettings:)];
    NSButton *open = [NSButton buttonWithTitle:CIRText(@"Open File…", @"Dosya Aç…") target:self action:@selector(openDocument:)];
    open.keyEquivalent = @"\r";
    NSStackView *buttons = [NSStackView stackViewWithViews:@[ settings, open ]];

    NSStackView *stack = [NSStackView stackViewWithViews:@[ title, _status, help, note, buttons ]];
    stack.orientation = NSUserInterfaceLayoutOrientationVertical;
    stack.alignment = NSLayoutAttributeLeading;
    stack.spacing = 14;
    stack.edgeInsets = NSEdgeInsetsMake(20, 24, 20, 24);
    _welcome = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 488, 360)
                                           styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable
                                             backing:NSBackingStoreBuffered
                                               defer:NO];
    _welcome.releasedWhenClosed = NO;
    _welcome.title = @"Circuit Quick Look";
    _welcome.contentView = stack;
    [_welcome center];
}

- (void)updateStatus {
    if (!_welcome) return;
    // The first character says what the user chose: + on, - off.
    NSString *own = pluginkit(@[ @"-m", @"-i", kPreviewExtension ]);
    if (own.length == 0)
        _status.stringValue = CIRText(@"⚠️ macOS has not found the extension yet. Move this app to the Applications folder and open it again.",
                                      @"⚠️ macOS eklentiyi henüz bulmadı. Bu uygulamayı Uygulamalar klasörüne taşıyıp yeniden açın.");
    else if ([own hasPrefix:@"-"])
        _status.stringValue = CIRText(@"⚠️ The extension is turned off. Turn it on in the extension settings, under Quick Look.",
                                      @"⚠️ Eklenti kapalı. Eklenti ayarlarında, Göz At (Quick Look) bölümünden açın.");
    else
        _status.stringValue = CIRText(@"✅ The Quick Look extension is active.", @"✅ Quick Look eklentisi etkin.");
}

// The name and the year come from NSHumanReadableCopyright in Info.plist.
- (void)showAbout:(id)sender {
    NSMutableParagraphStyle *centered = [[NSMutableParagraphStyle alloc] init];
    centered.alignment = NSTextAlignmentCenter;
    NSDictionary *style = @{
        NSFontAttributeName : [NSFont systemFontOfSize:NSFont.smallSystemFontSize],
        NSForegroundColorAttributeName : NSColor.secondaryLabelColor,
        NSParagraphStyleAttributeName : centered
    };
    NSString *free = CIRText(@"Free and open source, under the MIT License.", @"Ücretsiz ve açık kaynak, MIT Lisansı ile.");
    NSMutableAttributedString *credits =
        [[NSMutableAttributedString alloc] initWithString:[NSString stringWithFormat:@"%@\n\n%@\n\n", free, independent()] attributes:style];
    void (^link)(NSString *, NSURL *) = ^(NSString *title, NSURL *url) {
        NSMutableDictionary *look = [style mutableCopy];
        look[NSLinkAttributeName] = url;
        [credits appendAttributedString:[[NSAttributedString alloc] initWithString:title attributes:look]];
    };
    link(CIRText(@"Show all licenses", @"Tüm lisansları göster"), [self licenseFile]);
    [credits appendAttributedString:[[NSAttributedString alloc] initWithString:@"\n\n" attributes:style]];
    link(@"github.com/furkansariboga/circuit-quick-look", [NSURL URLWithString:@"https://github.com/furkansariboga/circuit-quick-look"]);
    [NSApp activateIgnoringOtherApps:YES];
    [NSApp orderFrontStandardAboutPanelWithOptions:@{NSAboutPanelOptionCredits : credits, NSAboutPanelOptionVersion : @""}];
}

// The license of this app and those of everything in it.
- (NSURL *)licenseFile { return [NSBundle.mainBundle.resourceURL URLByAppendingPathComponent:@"Licenses.txt"]; }
- (void)showLicenses:(id)sender { [NSWorkspace.sharedWorkspace openURL:[self licenseFile]]; }

- (void)openSettings:(id)sender {
    NSString *address = @"x-apple.systempreferences:com.apple.ExtensionsPreferences";
    if (@available(macOS 13, *)) address = @"x-apple.systempreferences:com.apple.LoginItems-Settings.extension";
    [NSWorkspace.sharedWorkspace openURL:[NSURL URLWithString:address]];
}

@end

static NSMenu *makeMenu(void) {
    NSMenu *bar = [[NSMenu alloc] init];
    NSMenu * (^add)(NSString *) = ^(NSString *title) {
        NSMenuItem *item = [bar addItemWithTitle:title action:nil keyEquivalent:@""];
        item.submenu = [[NSMenu alloc] initWithTitle:title];
        return item.submenu;
    };
    NSMenu *app = add(@"Circuit Quick Look");
    [app addItemWithTitle:CIRText(@"About Circuit Quick Look", @"Circuit Quick Look Hakkında") action:@selector(showAbout:) keyEquivalent:@""];
    [app addItemWithTitle:CIRText(@"Show Licenses", @"Lisansları Göster") action:@selector(showLicenses:) keyEquivalent:@""];
    [app addItemWithTitle:CIRText(@"Quick Look Setup…", @"Quick Look Kurulumu…") action:@selector(showWelcome:) keyEquivalent:@","];
    [app addItem:NSMenuItem.separatorItem];
    [app addItemWithTitle:CIRText(@"Hide Circuit Quick Look", @"Circuit Quick Look'u Gizle") action:@selector(hide:) keyEquivalent:@"h"];
    [app addItemWithTitle:CIRText(@"Quit Circuit Quick Look", @"Circuit Quick Look'tan Çık") action:@selector(terminate:) keyEquivalent:@"q"];
    NSMenu *file = add(CIRText(@"File", @"Dosya"));
    [file addItemWithTitle:CIRText(@"Open…", @"Aç…") action:@selector(openDocument:) keyEquivalent:@"o"];
    [file addItemWithTitle:CIRText(@"Close", @"Kapat") action:@selector(performClose:) keyEquivalent:@"w"];
    NSMenu *window = add(CIRText(@"Window", @"Pencere"));
    [window addItemWithTitle:CIRText(@"Minimize", @"Küçült") action:@selector(performMiniaturize:) keyEquivalent:@"m"];
    [window addItemWithTitle:CIRText(@"Zoom", @"Büyüt") action:@selector(performZoom:) keyEquivalent:@""];
    NSApp.windowsMenu = window;
    return bar;
}

int main() {
    @autoreleasepool {
        NSApplication *app = NSApplication.sharedApplication;
        AppDelegate *delegate = [[AppDelegate alloc] init];
        app.delegate = delegate;
        app.mainMenu = makeMenu();
        [app run];
    }
    return 0;
}
