// film-front PROCESS: brings a filmed game's desktop back into view while nobody is at the Mac.
//
// macOS sends a recorder 4 to 7 pictures a second of a window on a desktop that nobody looks at, such
// as behind a full-screen app, and 29 of one whose desktop is in view, even when another app is active.
//
// When the largest window of PROCESS is on a desktop out of sight and nobody has touched the Mac for two
// minutes, the game becomes the active app, which shows its desktop. On the first touch the app that was
// active before is active again. No window is moved. Each change prints {"active": "game" or "person"}.
// It ends on SIGINT or SIGTERM, or when standard input closes, so it cannot outlive the film.
//
// film-front --where PROCESS prints "no window", "on another desktop" or "in sight".
#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>
#import <libproc.h>

typedef enum { NONE, AWAY, IN_SIGHT } Where;
static const double ALONE = 120, AGAIN = 60;                                                   // seconds
static pid_t game = 0, person = 0;                                                             // person: whom to give the front back to

static Where find(const char *process) {
    NSNumber *window = nil;
    double most = 300 * 200;
    for (NSDictionary *w in CFBridgingRelease(CGWindowListCopyWindowInfo(kCGWindowListOptionAll, kCGNullWindowID))) {
        char name[256] = "";
        proc_name([w[(id)kCGWindowOwnerPID] intValue], name, sizeof name);
        if (strncmp(name, process, 30) || [w[(id)kCGWindowLayer] intValue]) continue;            // the kernel keeps 31 letters
        CGRect r = CGRectZero;
        CGRectMakeWithDictionaryRepresentation((CFDictionaryRef)w[(id)kCGWindowBounds], &r);
        if (r.size.width * r.size.height <= most) continue;
        most = r.size.width * r.size.height; window = w[(id)kCGWindowNumber]; game = [w[(id)kCGWindowOwnerPID] intValue];
    }
    if (!window) return NONE;
    for (NSDictionary *w in CFBridgingRelease(CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly, kCGNullWindowID)))
        if ([w[(id)kCGWindowNumber] isEqual:window]) return IN_SIGHT;
    return AWAY;
}

static void activate(pid_t pid, const char *who) {
    AXUIElementRef app = AXUIElementCreateApplication(pid);
    AXUIElementSetMessagingTimeout(app, 2);
    AXError failed = AXUIElementSetAttributeValue(app, kAXFrontmostAttribute, kCFBooleanTrue);
    CFRelease(app);
    printf("{\"active\": \"%s\", \"at\": %.0f, \"error\": %d}\n", who, [NSDate date].timeIntervalSince1970, failed);
    fflush(stdout);
}

static void take_turns(Where now, double idle) {
    static double tried = -1e9;
    pid_t front = NSWorkspace.sharedWorkspace.frontmostApplication.processIdentifier;
    double at = CFAbsoluteTimeGetCurrent();
    if (person && idle < 2) {
        if (front == game) activate(person, "person");
        person = 0;
    } else if (now == AWAY && idle >= ALONE && at - tried >= AGAIN) {
        if (front != game) person = front;
        tried = at;
        activate(game, "game");
    }
}

int main(int argc, const char **argv) { @autoreleasepool {
    if (argc == 3 && !strcmp(argv[1], "--where")) { printf("%s\n", (const char *[]){"no window", "on another desktop", "in sight"}[find(argv[2])]); return 0; }
    if (argc != 2) { fprintf(stderr, "usage: film-front PROCESS, or --where PROCESS\n"); return 1; }
    const char *process = argv[1];
    [NSApplication sharedApplication].activationPolicy = NSApplicationActivationPolicyAccessory;
    dispatch_source_t look = dispatch_source_create(DISPATCH_SOURCE_TYPE_TIMER, 0, 0, dispatch_get_main_queue());
    dispatch_source_set_timer(look, DISPATCH_TIME_NOW, NSEC_PER_SEC, NSEC_PER_SEC / 10);
    dispatch_source_set_event_handler(look, ^{ @autoreleasepool {
        Where now = find(process);
        if (now != NONE) take_turns(now, CGEventSourceSecondsSinceLastEventType(kCGEventSourceStateHIDSystemState, kCGAnyInputEventType));
    } });
    dispatch_resume(look);
    signal(SIGINT, SIG_IGN); signal(SIGTERM, SIG_IGN);
    for (NSNumber *sig in @[@(SIGINT), @(SIGTERM)]) {
        dispatch_source_t end = dispatch_source_create(DISPATCH_SOURCE_TYPE_SIGNAL, sig.intValue, 0, dispatch_get_main_queue());
        dispatch_source_set_event_handler(end, ^{ if (person) activate(person, "person"); exit(0); });
        dispatch_resume(end);
        CFBridgingRetain(end);
    }
    dispatch_source_t parent = dispatch_source_create(DISPATCH_SOURCE_TYPE_READ, 0, 0, dispatch_get_main_queue());
    dispatch_source_set_event_handler(parent, ^{ char some[64]; if (read(0, some, sizeof some) <= 0) exit(0); });
    dispatch_resume(parent);
    CFRunLoopRun();
} }
