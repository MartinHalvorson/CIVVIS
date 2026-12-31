// film-display WIDTH HEIGHT PROCESS: a screen that exists only in memory, for the game's window.
//
// macOS sends no pictures of a window on a desktop that nobody looks at, such as when another app is
// full screen, and its film falls from 29 pictures a second to 4. A window that is only covered can be
// filmed at full speed, but Civ VI itself draws 5 to 8 pictures a second while another app is active.
//
// The screen is WIDTH x HEIGHT points at two pixels a point, below and to the right of the main one.
// The first line printed is its id and frame as JSON. The game stays where the person has it. After
// the line "follow" on standard input, when the largest window of PROCESS has been on another desktop
// for three seconds, it moves to this screen, 1920 x 1108 points large (a title bar and a 3840 x 2160
// picture). When the person has been back on its desktop for a second, it returns to its place there.
// Each move prints {"moved": "away" or "back", "frame": ...}. When nobody has touched the Mac for two
// minutes the game becomes the active app, and the app that was active is active again as soon as
// somebody does. Each change prints {"active": "game" or "person"}. After the line "home" the window
// goes back to its desktop for good and only the active app still changes. The screen stays until SIGINT or
// SIGTERM, or until standard input closes, so it cannot outlive the film.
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

typedef enum { NONE, AWAY, IN_SIGHT } Where;

static Where listed(NSNumber *window) {
    for (NSDictionary *w in CFBridgingRelease(CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly, kCGNullWindowID)))
        if ([w[(id)kCGWindowNumber] isEqual:window]) return IN_SIGHT;
    return AWAY;
}

// Where the game's largest window is, and its frame.
static pid_t game_pid = 0;
static Where find(const char *process, CGRect *at) {
    NSNumber *game = nil;
    double most = 300 * 200;
    for (NSDictionary *w in CFBridgingRelease(CGWindowListCopyWindowInfo(kCGWindowListOptionAll, kCGNullWindowID))) {
        char name[256] = "";
        proc_name([w[(id)kCGWindowOwnerPID] intValue], name, sizeof name);
        if (strncmp(name, process, 30) || [w[(id)kCGWindowLayer] intValue]) continue;            // the kernel keeps 31 letters
        CGRect r = CGRectZero;
        CGRectMakeWithDictionaryRepresentation((CFDictionaryRef)w[(id)kCGWindowBounds], &r);
        if (r.size.width * r.size.height <= most) continue;
        most = r.size.width * r.size.height; game = w[(id)kCGWindowNumber]; *at = r;
        game_pid = [w[(id)kCGWindowOwnerPID] intValue];
    }
    return game ? listed(game) : NONE;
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

// Makes the game the active app while nobody is here. `person` is the app to give that back to.
static pid_t person_pid = 0;
static void activate(pid_t pid, const char *who) {
    AXUIElementRef app = AXUIElementCreateApplication(pid);
    AXUIElementSetMessagingTimeout(app, 2);
    AXError failed = AXUIElementSetAttributeValue(app, kAXFrontmostAttribute, kCFBooleanTrue);
    CFRelease(app);
    printf("{\"active\": \"%s\", \"at\": %.0f, \"error\": %d}\n", who, [NSDate date].timeIntervalSince1970, failed);
    fflush(stdout);
}
static void take_turns(double idle) {
    pid_t front = NSWorkspace.sharedWorkspace.frontmostApplication.processIdentifier;
    static double tried = -1e9;
    double now = CFAbsoluteTimeGetCurrent();
    if (person_pid && idle < 2) {
        if (front == game_pid) activate(person_pid, "person");
        person_pid = 0;
    } else if (idle >= 120 && front && front != game_pid && now - tried >= 60) {
        person_pid = front; tried = now;
        activate(game_pid, "game");
    }
}

static CGRect move(CGRect to) {
    CGRect at = CGRectZero;
    for (int pass = 0; kept && pass < 3; pass++) {
        AXValueRef where = AXValueCreate(kAXValueCGPointType, &to.origin), large = AXValueCreate(kAXValueCGSizeType, &to.size);
        AXUIElementSetAttributeValue(kept, kAXSizeAttribute, large);                           // each screen limits the size of what is on it
        AXUIElementSetAttributeValue(kept, kAXPositionAttribute, where);
        AXUIElementSetAttributeValue(kept, kAXSizeAttribute, large);
        CFRelease(where); CFRelease(large);
        CFTypeRef p = NULL, s = NULL;
        if (!AXUIElementCopyAttributeValue(kept, kAXPositionAttribute, &p)) { AXValueGetValue(p, kAXValueCGPointType, &at.origin); CFRelease(p); }
        if (!AXUIElementCopyAttributeValue(kept, kAXSizeAttribute, &s)) { AXValueGetValue(s, kAXValueCGSizeType, &at.size); CFRelease(s); }
        if (CGRectEqualToRect(at, to)) break;
        usleep(300000);
    }
    return at;
}

int main(int argc, const char **argv) { @autoreleasepool {
    if (argc == 3 && !strcmp(argv[1], "--where")) { CGRect at; printf("%s\n", (const char *[]){"no window", "on another desktop", "in sight"}[find(argv[2], &at)]); return 0; }
    int width = argc > 2 ? atoi(argv[1]) : 0, height = argc > 2 ? atoi(argv[2]) : 0;
    const char *process = argc > 3 ? argv[3] : NULL;
    if (width < 1920 || height < 1150 || !process) fail(@"usage: film-display WIDTH HEIGHT PROCESS, or --where PROCESS");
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
    // Only its corner touches the main screen's lower right corner. Beside it, a pointer moved off the edge would be lost on it.
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, NSEC_PER_SEC), dispatch_get_main_queue(), ^{
        CGRect main = CGDisplayBounds(CGMainDisplayID());
        if (CGMainDisplayID() == made) fail(@"the new screen became the main one");
        CGDisplayConfigRef change;
        CGBeginDisplayConfiguration(&change);
        CGConfigureDisplayMirrorOfDisplay(change, made, kCGNullDirectDisplay);
        CGConfigureDisplayOrigin(change, made, (int32_t)CGRectGetMaxX(main), (int32_t)CGRectGetMaxY(main));
        CGCompleteDisplayConfiguration(change, kCGConfigureForSession);
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, NSEC_PER_SEC), dispatch_get_main_queue(), ^{
            CGRect at = CGDisplayBounds(made);
            printf("{\"display\": %u, \"frame\": [%.0f, %.0f, %.0f, %.0f], \"pixels\": [%zu, %zu]}\n", made, at.origin.x, at.origin.y, at.size.width, at.size.height,
                   CGDisplayModeGetPixelWidth(CGDisplayCopyDisplayMode(made)), CGDisplayModeGetPixelHeight(CGDisplayCopyDisplayMode(made)));
            fflush(stdout);
        });
    });
    // A window nobody can see or click, left on the game's desktop: it is listed again when the person is back there.
    [NSApplication sharedApplication].activationPolicy = NSApplicationActivationPolicyAccessory;
    NSWindow *mark = [[NSWindow alloc] initWithContentRect:NSMakeRect(1, 1, 1, 1) styleMask:NSWindowStyleMaskBorderless backing:NSBackingStoreBuffered defer:NO];
    mark.releasedWhenClosed = NO; mark.ignoresMouseEvents = YES; mark.alphaValue = 0.01;
    __block int out = 0, back = 0;
    __block BOOL follow = NO, moved = NO, stay = NO;
    __block CGRect home = CGRectZero, last = CGRectZero;
    dispatch_source_t look = dispatch_source_create(DISPATCH_SOURCE_TYPE_TIMER, 0, 0, dispatch_get_main_queue());
    dispatch_source_set_timer(look, dispatch_time(DISPATCH_TIME_NOW, 5 * NSEC_PER_SEC), NSEC_PER_SEC, NSEC_PER_SEC / 10);
    dispatch_source_set_event_handler(look, ^{ @autoreleasepool {
        CGRect at = CGRectZero, mine = CGDisplayBounds(made), to;
        Where now = find(process, &at);
        if (now == NONE) return;
        BOOL here = CGRectContainsPoint(mine, CGPointMake(CGRectGetMidX(at), CGRectGetMidY(at)));
        Where person = mark.windowNumber > 0 ? listed(@(mark.windowNumber)) : NONE;
        if (now == IN_SIGHT && !here) {                                                        // its desktop is the one being looked at
            if (CGRectEqualToRect(at, last)) home = at;                                        // it slides while desktops change
            moved = NO;
            keep(process);
            if (person != IN_SIGHT) { [mark orderOut:nil]; [mark orderFrontRegardless]; }
        }
        if (follow) take_turns(CGEventSourceSecondsSinceLastEventType(kCGEventSourceStateHIDSystemState, kCGAnyInputEventType));
        last = at;
        out = now == AWAY ? out + 1 : 0;
        back = moved && here && person == IN_SIGHT ? back + 1 : 0;
        if (back >= 2) to = home;
        else if (follow && !stay && home.size.width && out >= 3 && (out - 3) % 10 == 0) to = CGRectMake(mine.origin.x, mine.origin.y + mine.size.height - 1108, 1920, 1108);
        else return;
        const char *way = back >= 2 ? "back" : "away";
        at = move(to);
        moved = CGRectContainsPoint(mine, CGPointMake(CGRectGetMidX(at), CGRectGetMidY(at)));
        back = 0;
        printf("{\"moved\": \"%s\", \"at\": %.0f, \"frame\": [%.0f, %.0f, %.0f, %.0f]}\n", way, [NSDate date].timeIntervalSince1970, at.origin.x, at.origin.y, at.size.width, at.size.height);
        fflush(stdout);
    } });
    dispatch_resume(look);
    signal(SIGINT, SIG_IGN); signal(SIGTERM, SIG_IGN); signal(SIGPIPE, SIG_DFL);
    for (NSNumber *sig in @[@(SIGINT), @(SIGTERM)]) {
        dispatch_source_t end = dispatch_source_create(DISPATCH_SOURCE_TYPE_SIGNAL, sig.intValue, 0, dispatch_get_main_queue());
        dispatch_source_set_event_handler(end, ^{
            if (person_pid) activate(person_pid, "person");
            // If filming goes on without this display, restore only a window
            // this helper moved and that is still on its own display.
            CGRect at = CGRectZero;
            if (moved && home.size.width && find(process, &at) != NONE &&
                CGRectContainsPoint(CGDisplayBounds(made), CGPointMake(CGRectGetMidX(at), CGRectGetMidY(at)))) {
                move(home);
            }
            exit(0);
        });
        dispatch_resume(end);
        CFBridgingRetain(end);
    }
    dispatch_source_t parent = dispatch_source_create(DISPATCH_SOURCE_TYPE_READ, 0, 0, dispatch_get_main_queue());
    dispatch_source_set_event_handler(parent, ^{
        char some[64];
        ssize_t got = read(0, some, sizeof some);
        if (got <= 0) exit(0);
        follow = YES;
        if (!memmem(some, got, "home", 4)) return;
        stay = YES;
        if (!moved) return;
        CGRect at = move(home);
        moved = NO;
        printf("{\"moved\": \"back\", \"at\": %.0f, \"frame\": [%.0f, %.0f, %.0f, %.0f]}\n", [NSDate date].timeIntervalSince1970, at.origin.x, at.origin.y, at.size.width, at.size.height);
        fflush(stdout);
    });
    dispatch_resume(parent);
    CFRunLoopRun();
    (void)display;
} }
