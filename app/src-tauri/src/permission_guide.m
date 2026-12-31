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

static NSPanel *guide;
static NSTimer *monitor;
static BOOL dropped;

static void finishGuide(BOOL returnToApp) {
    [monitor invalidate];
    monitor = nil;
    [guide close];
    guide = nil;
    if (returnToApp) {
        [NSRunningApplication.currentApplication activateWithOptions:NSApplicationActivateAllWindows];
    }
}

@interface MIABundleRow : NSView <NSDraggingSource>
@end

@implementation MIABundleRow
- (BOOL)acceptsFirstMouse:(NSEvent *)event { return YES; }
- (NSView *)hitTest:(NSPoint)point { return [super hitTest:point] ? self : nil; }
- (void)mouseDown:(NSEvent *)event {}
- (void)mouseDragged:(NSEvent *)event {
    NSURL *bundle = NSBundle.mainBundle.bundleURL;
    NSDraggingItem *item = [[NSDraggingItem alloc] initWithPasteboardWriter:bundle];
    NSBitmapImageRep *rep = [self bitmapImageRepForCachingDisplayInRect:self.bounds];
    [self cacheDisplayInRect:self.bounds toBitmapImageRep:rep];
    NSImage *image = [[NSImage alloc] initWithSize:self.bounds.size];
    [image addRepresentation:rep];
    [item setDraggingFrame:self.bounds contents:image];
    [self beginDraggingSessionWithItems:@[item] event:event source:self];
}
- (NSDragOperation)draggingSession:(NSDraggingSession *)session
        sourceOperationMaskForDraggingContext:(NSDraggingContext)context {
    return context == NSDraggingContextOutsideApplication
        ? NSDragOperationCopy | NSDragOperationLink | NSDragOperationGeneric : NSDragOperationNone;
}
- (void)draggingSession:(NSDraggingSession *)session willBeginAtPoint:(NSPoint)point {
    self.alphaValue = 0;
}
- (void)draggingSession:(NSDraggingSession *)session endedAtPoint:(NSPoint)point
              operation:(NSDragOperation)operation {
    self.alphaValue = 1;
    if (operation != NSDragOperationNone && self.window == guide) {
        dropped = YES;
        [guide orderOut:nil];
    }
}
- (void)resetCursorRects { [self addCursorRect:self.bounds cursor:NSCursor.openHandCursor]; }
@end

@interface MIAGuide : NSPanel
@end
@implementation MIAGuide
- (void)goBack:(id)sender { finishGuide(YES); }
@end

// Only inspect geometry. Window titles and pixels are unnecessary and unavailable
// before authorization. Quartz uses the top of the primary screen as its origin.
static NSRect settingsFrame(pid_t pid) {
    NSArray *windows = CFBridgingRelease(CGWindowListCopyWindowInfo(
        kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements, kCGNullWindowID));
    for (NSDictionary *info in windows) {
        if ([info[(id)kCGWindowOwnerPID] intValue] != pid || [info[(id)kCGWindowLayer] intValue]) continue;
        CGRect rect;
        if (!CGRectMakeWithDictionaryRepresentation((__bridge CFDictionaryRef)info[(id)kCGWindowBounds], &rect)) continue;
        if (rect.size.width < 500 || rect.size.height < 300) continue;
        rect.origin.y = NSMaxY(NSScreen.screens.firstObject.frame) - CGRectGetMaxY(rect);
        return rect;
    }
    return NSZeroRect;
}

static NSRect guideFrame(NSRect settings, BOOL access) {
    CGFloat width = MIN(530, NSWidth(settings) - 260);
    return NSMakeRect(NSMaxX(settings)-width-16, NSMinY(settings)+20, width, access ? 108 : 64);
}

static void addText(NSView *view, NSString *text, NSRect frame, CGFloat weight) {
    NSTextField *label = [NSTextField wrappingLabelWithString:text];
    label.font = [NSFont systemFontOfSize:13 weight:weight];
    label.textColor = NSColor.labelColor;
    CGFloat height = MIN(NSHeight(frame), [label sizeThatFits:frame.size].height);
    frame.origin.y += floor((NSHeight(frame)-height)/2);
    frame.size.height = height;
    label.frame = frame;
    label.autoresizingMask = NSViewWidthSizable;
    [view addSubview:label];
}

static void addRow(NSView *view, NSString *name, NSURL *url) {
    NSView *slot = [[NSView alloc] initWithFrame:NSMakeRect(54,14,NSWidth(view.bounds)-68,42)];
    slot.autoresizingMask = NSViewWidthSizable;
    slot.wantsLayer = YES;
    slot.layer.cornerRadius = 9;
    slot.layer.borderWidth = 1;
    slot.layer.borderColor = [NSColor colorWithWhite:1 alpha:0.14].CGColor;
    slot.layer.backgroundColor = [NSColor colorWithWhite:0 alpha:0.15].CGColor;
    [view addSubview:slot];
    MIABundleRow *row = [[MIABundleRow alloc] initWithFrame:slot.bounds];
    row.autoresizingMask = NSViewWidthSizable;
    NSImageView *icon = [NSImageView imageViewWithImage:[NSWorkspace.sharedWorkspace iconForFile:url.path]];
    icon.frame = NSMakeRect(7,6,30,30);
    [row addSubview:icon];
    addText(row,name,NSMakeRect(44,0,NSWidth(row.bounds)-50,42),NSFontWeightMedium);
    [slot addSubview:row];
}

static NSPanel *makeGuide(NSRect frame, BOOL access, NSString *help, NSString *back) {
    MIAGuide *panel = [[MIAGuide alloc] initWithContentRect:frame
        styleMask:NSWindowStyleMaskBorderless | NSWindowStyleMaskNonactivatingPanel
        backing:NSBackingStoreBuffered defer:NO];
    panel.releasedWhenClosed = NO;
    panel.hidesOnDeactivate = NO;
    panel.level = NSFloatingWindowLevel;
    panel.collectionBehavior = NSWindowCollectionBehaviorCanJoinAllSpaces | NSWindowCollectionBehaviorFullScreenAuxiliary;
    panel.backgroundColor = NSColor.clearColor;
    panel.opaque = NO;
    panel.hasShadow = YES;
    panel.appearance = [NSAppearance appearanceNamed:NSAppearanceNameDarkAqua];
    NSVisualEffectView *view = [[NSVisualEffectView alloc] initWithFrame:panel.contentView.bounds];
    view.material = NSVisualEffectMaterialPopover;
    view.state = NSVisualEffectStateActive;
    view.wantsLayer = YES;
    view.layer.cornerRadius = 17;
    view.layer.masksToBounds = YES;
    panel.contentView = view;
    NSButton *button = [NSButton buttonWithTitle:@"‹" target:panel action:@selector(goBack:)];
    button.bezelStyle = NSBezelStyleCircular;
    button.toolTip = back;
    button.accessibilityLabel = back;
    button.frame = NSMakeRect(12,16,32,32);
    [view addSubview:button];
    CGFloat y = access ? 60 : 10;
    NSImageView *arrow = [[NSImageView alloc] initWithFrame:NSMakeRect(59,y+6,30,32)];
    NSImage *symbol = [[NSImage alloc] initWithSize:NSMakeSize(30,32)];
    [symbol lockFocus];
    [@"⬆︎" drawAtPoint:NSZeroPoint withAttributes:@{NSFontAttributeName:[NSFont boldSystemFontOfSize:28],
        NSForegroundColorAttributeName:NSColor.systemBlueColor}];
    [symbol unlockFocus];
    arrow.image = symbol;
    arrow.imageScaling = NSImageScaleProportionallyUpOrDown;
    arrow.contentTintColor = NSColor.systemBlueColor;
    [view addSubview:arrow];
    NSURL *url = NSBundle.mainBundle.bundleURL;
    NSString *name = url.lastPathComponent.stringByDeletingPathExtension;
    addText(view,[help stringByReplacingOccurrencesOfString:@"{app}" withString:name],
            NSMakeRect(96,y,NSWidth(frame)-108,44),NSFontWeightRegular);
    if (access) addRow(view,name,url);
    return panel;
}

static void followSettings(BOOL access, NSString *help, NSString *back) {
    finishGuide(NO);
    dropped = NO;
    NSDate *deadline = [NSDate dateWithTimeIntervalSinceNow:180];
    __block BOOL seen = NO;
    monitor = [NSTimer timerWithTimeInterval:0.15 repeats:YES block:^(NSTimer *timer) {
        (void)timer;
        NSRunningApplication *front = NSWorkspace.sharedWorkspace.frontmostApplication;
        BOOL settings = [front.bundleIdentifier isEqualToString:@"com.apple.systempreferences"];
        BOOL ready = access ? AXIsProcessTrusted() : mia_mic_authorized();
        if (ready || deadline.timeIntervalSinceNow <= 0 || (seen && front.processIdentifier == NSProcessInfo.processInfo.processIdentifier)) {
            finishGuide(ready && settings);
            return;
        }
        if (!settings || dropped) { [guide orderOut:nil]; return; }
        NSRect bounds = settingsFrame(front.processIdentifier);
        if (NSIsEmptyRect(bounds)) { [guide orderOut:nil]; return; }
        seen = YES;
        NSRect frame = guideFrame(bounds,access);
        if (!guide || NSWidth(guide.frame) != NSWidth(frame)) {
            [guide close];
            guide = makeGuide(frame,access,help,back);
        }
        if (!NSEqualRects(guide.frame,frame)) [guide setFrame:frame display:YES];
        if (!guide.visible) [guide orderFrontRegardless];
    }];
    [NSRunLoop.mainRunLoop addTimer:monitor forMode:NSRunLoopCommonModes];
}

bool mia_guide_accessibility(const char *back, const char *help) {
    if (![NSThread isMainThread]) return false;
    if (AXIsProcessTrusted()) return true;
    if (!openPrivacy(@"Privacy_Accessibility")) return false;
    if ([NSBundle.mainBundle.bundleURL.pathExtension isEqualToString:@"app"])
        followSettings(YES,@(help),@(back));
    return true;
}

bool mia_configure_mic(const char *back, const char *help) {
    if (![NSThread isMainThread]) return false;
    if (mia_mic_authorized()) return true;
    if ([AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeAudio] == AVAuthorizationStatusNotDetermined) {
        [AVCaptureDevice requestAccessForMediaType:AVMediaTypeAudio completionHandler:^(BOOL granted) {
            (void)granted;
        }];
        return true;
    }
    if (!openPrivacy(@"Privacy_Microphone")) return false;
    followSettings(NO,@(help),@(back));
    return true;
}
