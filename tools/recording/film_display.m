// film-display WIDTH HEIGHT PROCESS: a screen that exists only in memory, for the game's window.
//
// macOS slows or stops drawing a window that nobody can see, and a film of it gets a few pictures a
// second. On a screen of its own the window stays in sight, whatever the person at the Mac does.
//
// The screen is WIDTH x HEIGHT points at two pixels a point, to the right of the main one. The first
// line printed is its id and frame as JSON. The game stays where the person has it for as long as it
// can be seen. After the line "follow" on standard input, when half of the largest window of PROCESS
// has been covered for three seconds, or the window is on a desktop nobody looks at, it moves to this
// screen, 1920 x 1108 points large (a title bar and a 3840 x 2160 picture), and {"moved": ...} is printed.
// The screen stays until SIGINT or SIGTERM, or until standard input closes, so it cannot outlive the film.
#import <AppKit/AppKit.h>
#import <CoreGraphics/CoreGraphics.h>
#import <ApplicationServices/ApplicationServices.h>
#import <libproc.h>

// CoreGraphics has these classes and does not declare them. Screen sharing tools use the same ones.
@interface CGVirtualDisplayMode : NSObject
- (instancetype)initWithWidth:(unsigned int)width height:(unsigned int)height refreshRate:(double)rate;
@end
@interface CGVirtualDisplaySettings : NSObject
@property (nonatomic) unsigned int hiDPI;
@property (nonatomic, copy) NSArray *modes;
@end
@interface CGVirtualDisplayDescriptor : NSObject
@property (nonatomic, retain) dispatch_queue_t queue;
@property (nonatomic, copy) NSString *name;
@property (nonatomic) unsigned int maxPixelsWide, maxPixelsHigh, vendorID, productID, serialNum;
@property (nonatomic) CGSize sizeInMillimeters;
@property (nonatomic, copy) void (^terminationHandler)(id, id);
@end
@interface CGVirtualDisplay : NSObject
- (instancetype)initWithDescriptor:(CGVirtualDisplayDescriptor *)descriptor;
- (BOOL)applySettings:(CGVirtualDisplaySettings *)settings;
@property (nonatomic, readonly) CGDirectDisplayID displayID;
@end

static void fail(NSString *why) { fprintf(stderr, "film-display: %s\n", why.UTF8String); exit(1); }

// How much of the game's window other windows cover, 1 when it is on no desktop in sight, -1 when there is none.
static double hidden(const char *process) {
    double (^area)(CGRect) = ^(CGRect r) { return r.size.width * r.size.height; };
    BOOL (^isGame)(NSDictionary *) = ^BOOL(NSDictionary *w) {
        char name[256] = "";
        proc_name([w[(id)kCGWindowOwnerPID] intValue], name, sizeof name);
        return !strncmp(name, process, 30) && [w[(id)kCGWindowLayer] intValue] == 0;           // the kernel keeps 31 letters
    };
    CGRect (^frame)(NSDictionary *) = ^CGRect(NSDictionary *w) {
        CGRect r = CGRectZero;
        CGRectMakeWithDictionaryRepresentation((CFDictionaryRef)w[(id)kCGWindowBounds], &r);
        return r;
    };
    NSArray *all = CFBridgingRelease(CGWindowListCopyWindowInfo(kCGWindowListOptionAll, kCGNullWindowID));
    NSNumber *game = nil;
    CGRect at = CGRectZero;
    for (NSDictionary *w in all)
        if (isGame(w) && area(frame(w)) > area(at)) { at = frame(w); game = w[(id)kCGWindowNumber]; }
    if (!game || area(at) < 300 * 200) return -1;
    NSArray *seen = CFBridgingRelease(CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements, kCGNullWindowID));
    NSMutableArray *front = [NSMutableArray new];
    BOOL found = NO;
    for (NSDictionary *w in seen) {                                                          // front to back
        if ([w[(id)kCGWindowNumber] isEqual:game]) { found = YES; break; }
        if ([w[(id)kCGWindowLayer] intValue] == 0 && [w[(id)kCGWindowAlpha] doubleValue] > .5 && !isGame(w)) [front addObject:[NSValue valueWithRect:frame(w)]];
    }
    if (!found) return 1;
    int under = 0, points = 0;
    for (int i = 0; i < 24; i++) for (int j = 0; j < 14; j++, points++) {
        NSPoint p = NSMakePoint(at.origin.x + (i + .5) * at.size.width / 24, at.origin.y + (j + .5) * at.size.height / 14);
        for (NSValue *r in front) if (NSPointInRect(p, r.rectValue)) { under++; break; }
    }
    return (double)under / points;
}

// The game's window for the Accessibility calls that move one. They find only windows on a desktop in
// sight, so this one is looked up while it can be seen and kept for when it cannot.
static AXUIElementRef kept = NULL;
static void keep(const char *process) {
    pid_t pids[4096];
    int count = proc_listallpids(pids, sizeof pids);
    for (int i = 0; i < count; i++) {
        char name[256] = "";
        proc_name(pids[i], name, sizeof name);
        if (strncmp(name, process, 30)) continue;
        AXUIElementRef app = AXUIElementCreateApplication(pids[i]);
        AXUIElementSetMessagingTimeout(app, 2);
        CFArrayRef windows = NULL;
        AXUIElementCopyAttributeValue(app, kAXWindowsAttribute, (CFTypeRef *)&windows);
        double most = 300 * 200;
        for (CFIndex j = 0; windows && j < CFArrayGetCount(windows); j++) {
            AXUIElementRef window = CFArrayGetValueAtIndex(windows, j);
            CFTypeRef value = NULL;
            CGSize size = CGSizeZero;
            if (!AXUIElementCopyAttributeValue(window, kAXSizeAttribute, &value)) { AXValueGetValue(value, kAXValueCGSizeType, &size); CFRelease(value); }
            if (size.width * size.height <= most) continue;
            most = size.width * size.height;
            if (kept) CFRelease(kept);
            kept = CFRetain(window);
            AXUIElementSetMessagingTimeout(kept, 5);
        }
        if (windows) CFRelease(windows);
        CFRelease(app);
    }
}

static CGRect move(CGRect to) {
    CGRect at = CGRectZero;
    for (int pass = 0; kept && pass < 2; pass++) {                                             // the game holds a new size to its old place at first
        AXValueRef where = AXValueCreate(kAXValueCGPointType, &to.origin), large = AXValueCreate(kAXValueCGSizeType, &to.size);
        AXUIElementSetAttributeValue(kept, kAXPositionAttribute, where);
        AXUIElementSetAttributeValue(kept, kAXSizeAttribute, large);
        AXUIElementSetAttributeValue(kept, kAXPositionAttribute, where);
        CFRelease(where); CFRelease(large);
        CFTypeRef p = NULL, s = NULL;
        if (!AXUIElementCopyAttributeValue(kept, kAXPositionAttribute, &p)) { AXValueGetValue(p, kAXValueCGPointType, &at.origin); CFRelease(p); }
        if (!AXUIElementCopyAttributeValue(kept, kAXSizeAttribute, &s)) { AXValueGetValue(s, kAXValueCGSizeType, &at.size); CFRelease(s); }
        if (CGRectEqualToRect(at, to)) break;
    }
    return at;
}

int main(int argc, const char **argv) { @autoreleasepool {
    if (argc == 3 && !strcmp(argv[1], "--hidden")) { printf("%.2f\n", hidden(argv[2])); return 0; }
    int width = argc > 2 ? atoi(argv[1]) : 0, height = argc > 2 ? atoi(argv[2]) : 0;
    const char *process = argc > 3 ? argv[3] : NULL;
    if (width < 1920 || height < 1150 || !process) fail(@"usage: film-display WIDTH HEIGHT PROCESS, or --hidden PROCESS");
    for (NSString *name in @[@"CGVirtualDisplay", @"CGVirtualDisplayDescriptor", @"CGVirtualDisplaySettings", @"CGVirtualDisplayMode"])
        if (!NSClassFromString(name)) fail([name stringByAppendingString:@" is not in this macOS"]);
    CGVirtualDisplayDescriptor *what = [NSClassFromString(@"CGVirtualDisplayDescriptor") new];
    what.queue = dispatch_get_main_queue();
    what.name = @"CIVVIS film";
    what.maxPixelsWide = width * 2; what.maxPixelsHigh = height * 2;
    what.sizeInMillimeters = CGSizeMake(width * 25.4 / 110, height * 25.4 / 110);
    what.vendorID = 0xC1F1; what.productID = 0xF11; what.serialNum = 1;
    what.terminationHandler = ^(id a, id b) { exit(2); };
    CGVirtualDisplay *display = [[NSClassFromString(@"CGVirtualDisplay") alloc] initWithDescriptor:what];
    if (!display) fail(@"macOS did not make the screen");
    CGVirtualDisplaySettings *settings = [NSClassFromString(@"CGVirtualDisplaySettings") new];
    settings.hiDPI = 1;
    settings.modes = @[[[NSClassFromString(@"CGVirtualDisplayMode") alloc] initWithWidth:width height:height refreshRate:60]];
    if (![display applySettings:settings]) fail(@"macOS did not take the screen's size");
    CGDirectDisplayID made = display.displayID;
    // The first time, put it beside the main screen with the tops level. macOS remembers where a person moved it.
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, NSEC_PER_SEC), dispatch_get_main_queue(), ^{
        CGRect main = CGDisplayBounds(CGMainDisplayID());
        if (CGMainDisplayID() == made) fail(@"the new screen became the main one");
        CGDisplayConfigRef change;
        if (CGDisplayMirrorsDisplay(made) != kCGNullDirectDisplay || CGRectIntersectsRect(main, CGDisplayBounds(made))) {
            CGBeginDisplayConfiguration(&change);
            CGConfigureDisplayMirrorOfDisplay(change, made, kCGNullDirectDisplay);
            CGConfigureDisplayOrigin(change, made, (int32_t)CGRectGetMaxX(main), 0);
            CGCompleteDisplayConfiguration(change, kCGConfigureForSession);
        }
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, NSEC_PER_SEC), dispatch_get_main_queue(), ^{
            CGRect at = CGDisplayBounds(made);
            printf("{\"display\": %u, \"frame\": [%.0f, %.0f, %.0f, %.0f], \"pixels\": [%zu, %zu]}\n", made, at.origin.x, at.origin.y, at.size.width, at.size.height,
                   CGDisplayModeGetPixelWidth(CGDisplayCopyDisplayMode(made)), CGDisplayModeGetPixelHeight(CGDisplayCopyDisplayMode(made)));
            fflush(stdout);
        });
    });
    __block int out = 0;
    __block BOOL follow = NO;
    dispatch_source_t look = dispatch_source_create(DISPATCH_SOURCE_TYPE_TIMER, 0, 0, dispatch_get_main_queue());
    dispatch_source_set_timer(look, dispatch_time(DISPATCH_TIME_NOW, 5 * NSEC_PER_SEC), NSEC_PER_SEC, NSEC_PER_SEC / 10);
    dispatch_source_set_event_handler(look, ^{ @autoreleasepool {
        double part = hidden(process);
        if (part >= 0 && part < 1) keep(process);
        out = part >= .5 ? out + 1 : 0;
        if (!follow || out < 3 || (out - 3) % 10) return;
        CGRect mine = CGDisplayBounds(made), at = move(CGRectMake(mine.origin.x, mine.origin.y + mine.size.height - 1108, 1920, 1108));
        printf("{\"moved\": %s, \"hidden\": %.2f, \"frame\": [%.0f, %.0f, %.0f, %.0f]}\n", CGRectContainsPoint(mine, CGPointMake(CGRectGetMidX(at), CGRectGetMidY(at))) ? "true" : "false",
               part, at.origin.x, at.origin.y, at.size.width, at.size.height);
        fflush(stdout);
    } });
    dispatch_resume(look);
    signal(SIGINT, SIG_IGN); signal(SIGTERM, SIG_IGN); signal(SIGPIPE, SIG_DFL);
    for (NSNumber *sig in @[@(SIGINT), @(SIGTERM)]) {
        dispatch_source_t end = dispatch_source_create(DISPATCH_SOURCE_TYPE_SIGNAL, sig.intValue, 0, dispatch_get_main_queue());
        dispatch_source_set_event_handler(end, ^{ exit(0); });
        dispatch_resume(end);
        CFBridgingRetain(end);
    }
    dispatch_source_t parent = dispatch_source_create(DISPATCH_SOURCE_TYPE_READ, 0, 0, dispatch_get_main_queue());
    dispatch_source_set_event_handler(parent, ^{ char some[64]; if (read(0, some, sizeof some) <= 0) exit(0); follow = YES; });
    dispatch_resume(parent);
    CFRunLoopRun();
    (void)display;
} }
