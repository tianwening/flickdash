// Reports the display and Space situation of this machine.
//
// The geometry of a window is not enough to prove that the user cannot see
// it: a window can be placed on the built-in display and still end up in a
// full screen Space of the main display. This tool reads the Spaces
// directly, so a test can decide whether it is safe to show a window.
//
// The output is one `key=value` line per fact, so a shell script can
// consume it without a parser.

#import <AppKit/AppKit.h>
#import <CoreGraphics/CoreGraphics.h>
#import <dlfcn.h>
#import <Foundation/Foundation.h>
#include <string.h>

typedef int (*MainConnectionFn)(void);
typedef int (*GetActiveSpaceFn)(int);
typedef CFArrayRef (*CopyManagedDisplaySpacesFn)(int);
typedef CFArrayRef (*CopySpacesForWindowsFn)(int, int, CFArrayRef, int);

static int numberOf(CFDictionaryRef dict, CFStringRef key) {
    CFTypeRef value = CFDictionaryGetValue(dict, key);
    if (value == NULL || CFGetTypeID(value) != CFNumberGetTypeID()) {
        return -1;
    }
    int result = 0;
    CFNumberGetValue((CFNumberRef)value, kCFNumberIntType, &result);
    return result;
}

static int booleanOf(CFDictionaryRef dict, CFStringRef key) {
    CFTypeRef value = CFDictionaryGetValue(dict, key);
    if (value == NULL || CFGetTypeID(value) != CFNumberGetTypeID()) {
        return 0;
    }
    int result = 0;
    CFNumberGetValue((CFNumberRef)value, kCFNumberIntType, &result);
    return result != 0;
}

// Prints the Space ids of one window as a comma separated list.
static void printWindowSpaces(CopySpacesForWindowsFn copySpacesForWindows, int connection,
                              CGWindowID windowID) {
    int windowNumber = (int)windowID;
    CFNumberRef number = CFNumberCreate(NULL, kCFNumberIntType, &windowNumber);
    CFArrayRef windowIDs =
        CFArrayCreate(NULL, (const void **)&number, 1, &kCFTypeArrayCallBacks);
    CFArrayRef spaces = copySpacesForWindows(connection, 0x7, windowIDs, 1);
    if (spaces != NULL) {
        CFIndex count = CFArrayGetCount(spaces);
        for (CFIndex index = 0; index < count; index++) {
            CFTypeRef value = CFArrayGetValueAtIndex(spaces, index);
            if (CFGetTypeID(value) == CFNumberGetTypeID()) {
                int id = 0;
                CFNumberGetValue((CFNumberRef)value, kCFNumberIntType, &id);
                printf("%s%d", index == 0 ? "" : ",", id);
            }
        }
        CFRelease(spaces);
    }
    CFRelease(windowIDs);
    CFRelease(number);
}

int main(int argc, const char *argv[]) {
    void *sky = dlopen(
        "/System/Library/PrivateFrameworks/SkyLight.framework/SkyLight", RTLD_LAZY);
    if (sky == NULL) {
        printf("error=the space functions are not available\n");
        return 2;
    }
    MainConnectionFn mainConnection =
        (MainConnectionFn)dlsym(sky, "CGSMainConnectionID");
    GetActiveSpaceFn getActiveSpace =
        (GetActiveSpaceFn)dlsym(sky, "CGSGetActiveSpace");
    CopyManagedDisplaySpacesFn copyManaged =
        (CopyManagedDisplaySpacesFn)dlsym(sky, "CGSCopyManagedDisplaySpaces");
    CopySpacesForWindowsFn copySpacesForWindows =
        (CopySpacesForWindowsFn)dlsym(sky, "CGSCopySpacesForWindows");
    if (mainConnection == NULL || getActiveSpace == NULL || copyManaged == NULL ||
        copySpacesForWindows == NULL) {
        printf("error=the space functions are not available\n");
        return 2;
    }
    int connection = mainConnection();

    NSMutableDictionary<NSNumber *, NSString *> *names = [NSMutableDictionary dictionary];
    for (NSScreen *screen in NSScreen.screens) {
        NSNumber *number = screen.deviceDescription[@"NSScreenNumber"];
        if (number == nil) {
            continue;
        }
        names[number] = screen.localizedName;
    }

    CGDirectDisplayID displayList[32];
    uint32_t displayCount = 32;
    CGGetOnlineDisplayList(displayCount, displayList, &displayCount);
    CGDirectDisplayID mainDisplay = CGMainDisplayID();

    for (uint32_t index = 0; index < displayCount; index++) {
        CGDirectDisplayID display = displayList[index];
        CGRect bounds = CGDisplayBounds(display);
        NSString *name = names[@(display)] ?: @"unknown";
        CFUUIDRef uuid = CGDisplayCreateUUIDFromDisplayID(display);
        NSString *uuidString = uuid == NULL
            ? @"unknown"
            : (__bridge_transfer NSString *)CFUUIDCreateString(NULL, uuid);
        if (uuid != NULL) {
            CFRelease(uuid);
        }
        NSString *lowered = name.lowercaseString;
        int builtin = [lowered containsString:@"built-in"] ||
                      [name containsString:@"内建"] ||
                      [name containsString:@"内置"] ||
                      [lowered containsString:@"liquid retina"];
        int mirrored = CGDisplayIsInMirrorSet(display) != 0;
        printf(
            "display=%u name=\"%s\" uuid=%s bounds=%.0f,%.0f,%.0f,%.0f main=%d "
            "builtin=%d mirrored=%d active=%d asleep=%d\n",
            display, name.UTF8String, uuidString.UTF8String, bounds.origin.x,
            bounds.origin.y, bounds.size.width, bounds.size.height,
            display == mainDisplay ? 1 : 0, builtin, mirrored,
            CGDisplayIsActive(display) ? 1 : 0, CGDisplayIsAsleep(display) ? 1 : 0);
    }
    printf("active_space=%d\n", getActiveSpace(connection));

    CFArrayRef managed = copyManaged(connection);
    if (managed != NULL) {
        CFIndex count = CFArrayGetCount(managed);
        for (CFIndex index = 0; index < count; index++) {
            CFDictionaryRef entry =
                (CFDictionaryRef)CFArrayGetValueAtIndex(managed, index);
            CFTypeRef identifier = CFDictionaryGetValue(entry, CFSTR("Display Identifier"));
            NSString *display = @"unknown";
            if (identifier != NULL && CFGetTypeID(identifier) == CFStringGetTypeID()) {
                display = (__bridge NSString *)identifier;
            }
            int current = -1;
            CFTypeRef currentSpace = CFDictionaryGetValue(entry, CFSTR("Current Space"));
            if (currentSpace != NULL && CFGetTypeID(currentSpace) == CFDictionaryGetTypeID()) {
                current = numberOf((CFDictionaryRef)currentSpace, CFSTR("ManagedSpaceID"));
            }
            CFTypeRef spaces = CFDictionaryGetValue(entry, CFSTR("Spaces"));
            if (spaces == NULL || CFGetTypeID(spaces) != CFArrayGetTypeID()) {
                continue;
            }
            CFArrayRef spaceArray = (CFArrayRef)spaces;
            CFIndex spaceCount = CFArrayGetCount(spaceArray);
            for (CFIndex spaceIndex = 0; spaceIndex < spaceCount; spaceIndex++) {
                CFDictionaryRef space = (CFDictionaryRef)CFArrayGetValueAtIndex(
                    spaceArray, spaceIndex);
                int id = numberOf(space, CFSTR("ManagedSpaceID"));
                int fullScreen = booleanOf(space, CFSTR("IsFullScreen"));
                int visible = booleanOf(space, CFSTR("UserVisible"));
                printf(
                    "space=%d display=\"%s\" current=%d fullscreen=%d visible=%d\n", id,
                    display.UTF8String, id == current ? 1 : 0, fullScreen, visible);
            }
        }
        CFRelease(managed);
    }

    // The Spaces of one window, given as the first argument.
    if (argc > 1 && argv[1][0] != '-') {
        CGWindowID windowID = (CGWindowID)atoi(argv[1]);
        printf("window=%u spaces=", windowID);
        printWindowSpaces(copySpacesForWindows, connection, windowID);
        printf("\n");
    }
    // Every window of one process: `--pid <pid>`.
    if (argc > 2 && strcmp(argv[1], "--pid") == 0) {
        pid_t wanted = (pid_t)atoi(argv[2]);
        CFArrayRef windowList = CGWindowListCopyWindowInfo(
            kCGWindowListOptionAll, kCGNullWindowID);
        if (windowList != NULL) {
            CFIndex count = CFArrayGetCount(windowList);
            for (CFIndex index = 0; index < count; index++) {
                CFDictionaryRef window =
                    (CFDictionaryRef)CFArrayGetValueAtIndex(windowList, index);
                pid_t owner =
                    (pid_t)numberOf(window, CFSTR("kCGWindowOwnerPID"));
                if (owner != wanted) {
                    continue;
                }
                CGWindowID id =
                    (CGWindowID)numberOf(window, CFSTR("kCGWindowNumber"));
                int layer = numberOf(window, CFSTR("kCGWindowLayer"));
                CFTypeRef boundsValue =
                    CFDictionaryGetValue(window, CFSTR("kCGWindowBounds"));
                CGRect rect = CGRectZero;
                if (boundsValue != NULL) {
                    CGRectMakeWithDictionaryRepresentation(
                        (CFDictionaryRef)boundsValue, &rect);
                }
                printf("app_window=%u pid=%d layer=%d bounds=%.0f,%.0f,%.0f,%.0f spaces=",
                       id, (int)owner, layer, rect.origin.x, rect.origin.y,
                       rect.size.width, rect.size.height);
                printWindowSpaces(copySpacesForWindows, connection, id);
                printf("\n");
            }
            CFRelease(windowList);
        }
    }

    // A window that covers the whole main display is a full screen window. A
    // window shown while such a window is active can be pulled into its
    // Space, which is how a window on the built-in display ends up on the
    // main display.
    CGWindowListOption options =
        kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements;
    CFArrayRef windows = CGWindowListCopyWindowInfo(options, kCGNullWindowID);
    printf("window_count=%ld\n", windows == NULL ? -1 : (long)CFArrayGetCount(windows));
    if (windows != NULL) {
        CFIndex count = CFArrayGetCount(windows);
        for (CFIndex index = 0; index < count; index++) {
            CFDictionaryRef window =
                (CFDictionaryRef)CFArrayGetValueAtIndex(windows, index);
            if (numberOf(window, CFSTR("kCGWindowLayer")) != 0) {
                continue;
            }
            CFTypeRef boundsValue = CFDictionaryGetValue(window, CFSTR("kCGWindowBounds"));
            if (boundsValue == NULL) {
                continue;
            }
            CGRect rect = CGRectZero;
            if (!CGRectMakeWithDictionaryRepresentation(
                    (CFDictionaryRef)boundsValue, &rect)) {
                continue;
            }
            CFTypeRef owner = CFDictionaryGetValue(window, CFSTR("kCGWindowOwnerName"));
            NSString *ownerName = @"unknown";
            if (owner != NULL && CFGetTypeID(owner) == CFStringGetTypeID()) {
                ownerName = (__bridge NSString *)owner;
            }
            CGDirectDisplayID list[32];
            uint32_t displayCountNow = 32;
            CGGetOnlineDisplayList(displayCountNow, list, &displayCountNow);
            for (uint32_t displayIndex = 0; displayIndex < displayCountNow;
                 displayIndex++) {
                CGRect screen = CGDisplayBounds(list[displayIndex]);
                BOOL covers = rect.size.width >= screen.size.width - 2 &&
                              rect.size.height >= screen.size.height - 2 &&
                              rect.origin.x <= screen.origin.x + 2 &&
                              rect.origin.y <= screen.origin.y + 2;
                if (covers) {
                    printf(
                        "fullscreen_window display=%u owner=\"%s\" rect=%.0f,%.0f,%.0f,%.0f\n",
                        list[displayIndex], ownerName.UTF8String, rect.origin.x,
                        rect.origin.y, rect.size.width, rect.size.height);
                }
            }
        }
        CFRelease(windows);
    }
    return 0;
}
