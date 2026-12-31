// Run on macOS with a GUI session. No live permission changes or Settings UI required.
// clang -fobjc-arc -framework AppKit -framework AVFoundation -framework ApplicationServices permission-guide.test.m -o /tmp/test-guide && /tmp/test-guide
#import "../src-tauri/src/permission_guide.m"

static void checkLayout(NSRect settings) {
    NSRect frame = guideFrame(settings, YES);
    assert(NSContainsRect(settings, frame));
    assert(NSMaxX(frame) == NSMaxX(settings) - 16);
    assert(NSMinY(frame) == NSMinY(settings) + 20);
    NSPanel *panel = makeGuide(frame, YES, @"Drag {app}", @"Back");
    for (NSNumber *x in @[@75, @118, @(NSWidth(frame) - 34)]) {
        NSView *hit = [panel.contentView hitTest:NSMakePoint(x.floatValue, 34)];
        assert([hit isKindOfClass:MIABundleRow.class]);
    }
    [panel close];

    NSPanel *mic = makeGuide(guideFrame(settings, NO), NO, @"Enable {app}", @"Back");
    assert(![[mic.contentView hitTest:NSMakePoint(74, 34)] isKindOfClass:MIABundleRow.class]);
    [mic close];
}

int main(void) {
    @autoreleasepool {
        [NSApplication sharedApplication];
        checkLayout(NSMakeRect(176, 117, 821, 956));
        checkLayout(NSMakeRect(-650, 300, 620, 540));
    }
}
