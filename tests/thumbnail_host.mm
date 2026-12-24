// Asks the system for thumbnails, as Finder does, so that the installed extension
// runs in its own process:
//
//   thumbnail-host <directory for pictures> <file> ...
#import <Cocoa/Cocoa.h>
#import <QuickLookThumbnailing/QuickLookThumbnailing.h>

int main(int argc, char **argv) {
    @autoreleasepool {
        __block int failures = 0;
        for (int i = 2; i < argc; ++i) {
            NSURL *url = [NSURL fileURLWithPath:@(argv[i])];
            for (NSNumber *side in @[ @32, @512 ]) {
                // Only a real thumbnail; the icon of the type doesn't count.
                QLThumbnailGenerationRequest *request =
                    [[QLThumbnailGenerationRequest alloc] initWithFileAtURL:url size:CGSizeMake(side.doubleValue, side.doubleValue) scale:1
                                                        representationTypes:QLThumbnailGenerationRequestRepresentationTypeThumbnail];
                dispatch_semaphore_t done = dispatch_semaphore_create(0);
                CFAbsoluteTime start = CFAbsoluteTimeGetCurrent();
                [QLThumbnailGenerator.sharedGenerator generateBestRepresentationForRequest:request
                                                                         completionHandler:^(QLThumbnailRepresentation *thumbnail, NSError *error) {
                    if (thumbnail) {
                        NSBitmapImageRep *rep = [[NSBitmapImageRep alloc] initWithCGImage:thumbnail.CGImage];
                        printf("ok   %s %dx%d in %.0f ms\n", url.lastPathComponent.UTF8String, (int)rep.pixelsWide, (int)rep.pixelsHigh,
                               (CFAbsoluteTimeGetCurrent() - start) * 1000);
                        NSString *name = [NSString stringWithFormat:@"%s/thumbnail-%@-%@.png", argv[1], url.lastPathComponent, side];
                        [[rep representationUsingType:NSBitmapImageFileTypePNG properties:@{}] writeToFile:name atomically:YES];
                    } else {
                        ++failures;
                        printf("FAIL %s: %s\n", url.lastPathComponent.UTF8String, error.localizedDescription.UTF8String);
                    }
                    dispatch_semaphore_signal(done);
                }];
                if (dispatch_semaphore_wait(done, dispatch_time(DISPATCH_TIME_NOW, 40 * NSEC_PER_SEC))) ++failures, puts("FAIL no answer");
            }
        }
        return failures != 0;
    }
}
