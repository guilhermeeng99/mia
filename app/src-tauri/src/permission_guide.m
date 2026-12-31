// The only draggable payload is the running bundle, including its real signing identity.
#import <AppKit/AppKit.h>
#import <AVFoundation/AVFoundation.h>
#import <ApplicationServices/ApplicationServices.h>
#include <stdbool.h>

bool mia_mic_authorized(void) {
    return [AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeAudio] == AVAuthorizationStatusAuthorized;
}

static BOOL openPrivacy(NSString *pane) {
    NSString *link = [@"x-apple.systempreferences:com.apple.preference.security?" stringByAppendingString:pane];
    return [NSWorkspace.sharedWorkspace openURL:[NSURL URLWithString:link]];
}

bool mia_configure_mic(void) {
    if (mia_mic_authorized()) return true;
    if ([AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeAudio] != AVAuthorizationStatusNotDetermined)
        return openPrivacy(@"Privacy_Microphone");
    [AVCaptureDevice requestAccessForMediaType:AVMediaTypeAudio completionHandler:^(BOOL granted) {
        // The Hub re-reads authorization on focus and while setup is visible.
        (void)granted;
    }];
    return true;
}

@interface MIABundleIcon : NSImageView <NSDraggingSource>
@end

@implementation MIABundleIcon
- (BOOL)acceptsFirstMouse:(NSEvent *)event { return YES; }
- (BOOL)mouseDownCanMoveWindow { return NO; }
- (void)mouseDown:(NSEvent *)event { /* Wait for a real drag. */ }
- (void)mouseDragged:(NSEvent *)event {
    NSURL *bundle = NSBundle.mainBundle.bundleURL;
    NSDraggingItem *item = [[NSDraggingItem alloc] initWithPasteboardWriter:bundle];
    [item setDraggingFrame:self.bounds contents:self.image];
    [self beginDraggingSessionWithItems:@[item] event:event source:self];
}
- (NSDragOperation)draggingSession:(NSDraggingSession *)session
        sourceOperationMaskForDraggingContext:(NSDraggingContext)context {
    return context == NSDraggingContextOutsideApplication
        ? NSDragOperationCopy | NSDragOperationLink | NSDragOperationGeneric : NSDragOperationNone;
}
- (void)resetCursorRects {
    [self addCursorRect:self.bounds cursor:NSCursor.openHandCursor];
}
@end

static NSPanel *guide;
static NSTimer *monitor;

static void addText(NSView *view, NSString *text, NSRect frame, CGFloat size, CGFloat weight) {
    NSTextField *label = [NSTextField wrappingLabelWithString:text];
    label.frame = frame;
    label.alignment = NSTextAlignmentCenter;
    label.font = [NSFont systemFontOfSize:size weight:weight];
    label.textColor = [NSColor colorWithWhite:0.13 alpha:1];
    [view addSubview:label];
}

static NSPanel *makeGuide(NSString *title) {
    NSRect screen = (NSApp.mainWindow.screen ?: NSScreen.mainScreen).visibleFrame;
    NSRect frame = NSMakeRect(NSMaxX(screen)-336, NSMidY(screen)-133, 320, 266);
    NSPanel *panel = [[NSPanel alloc] initWithContentRect:frame
        styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable | NSWindowStyleMaskNonactivatingPanel
        backing:NSBackingStoreBuffered defer:NO];
    panel.title = title;
    panel.titlebarAppearsTransparent = YES;
    panel.releasedWhenClosed = NO;
    panel.hidesOnDeactivate = NO;
    panel.movableByWindowBackground = YES;
    panel.level = NSFloatingWindowLevel;
    panel.collectionBehavior = NSWindowCollectionBehaviorCanJoinAllSpaces | NSWindowCollectionBehaviorFullScreenAuxiliary;
    panel.backgroundColor = [NSColor colorWithSRGBRed:1 green:0.94 blue:0.91 alpha:1];
    panel.appearance = [NSAppearance appearanceNamed:NSAppearanceNameAqua];
    return panel;
}

static void populateGuide(NSView *view, NSString *help) {
    NSURL *url = NSBundle.mainBundle.bundleURL;
    NSString *name = url.lastPathComponent.stringByDeletingPathExtension;
    addText(view,help,NSMakeRect(18,152,284,104),16,NSFontWeightMedium);
    MIABundleIcon *icon = [[MIABundleIcon alloc] initWithFrame:NSMakeRect(108,45,104,104)];
    icon.image = [NSWorkspace.sharedWorkspace iconForFile:url.path];
    icon.imageScaling = NSImageScaleProportionallyUpOrDown;
    icon.accessibilityLabel = name;
    [view addSubview:icon];
    addText(view,name,NSMakeRect(12,10,296,30),18,NSFontWeightBold);
}

static void monitorGuide(void) {
    [monitor invalidate];
    NSDate *deadline = [NSDate dateWithTimeIntervalSinceNow:180];
    monitor = [NSTimer scheduledTimerWithTimeInterval:0.6 repeats:YES block:^(NSTimer *timer) {
        if (guide.visible && !AXIsProcessTrusted() && deadline.timeIntervalSinceNow > 0) return;
        [timer invalidate];
        [guide close];
        guide = nil;
        monitor = nil;
    }];
}

bool mia_guide_accessibility(const char *title, const char *help) {
    if (![NSThread isMainThread]) return false;
    if (AXIsProcessTrusted()) return true;
    if (!openPrivacy(@"Privacy_Accessibility")) return false;
    if (![NSBundle.mainBundle.bundleURL.pathExtension isEqualToString:@"app"]) return true;
    [guide close];
    guide = makeGuide([NSString stringWithUTF8String:title]);
    populateGuide(guide.contentView, [NSString stringWithUTF8String:help]);
    [guide orderFrontRegardless];
    monitorGuide();
    return true;
}
