//
//  MKeyManager.m
//  ModernKey
//
//  Created by mantrandev on 1/27/19.
//  Copyright © mantrandev. All rights reserved.
//

#import "MKeyManager.h"
#import <os/log.h>

extern void MKeyInit(void);
extern void RequestNewSession(void);
extern os_log_t _mkeyLog;
extern CGEventRef MKeyCallback(CGEventTapProxy proxy,
                               CGEventType type,
                               CGEventRef event,
                               void *refcon);

@implementation MKeyManager

static BOOL               _isInited = NO;
static CFMachPortRef      eventTap;
static CGEventMask        eventMask;
static CFRunLoopSourceRef runLoopSource;
static CFRunLoopRef       _eventTapRunLoop = NULL;

static CGEventRef eventTapCallback(CGEventTapProxy proxy,
                                   CGEventType type,
                                   CGEventRef event,
                                   void *refcon) {
    if (type == kCGEventTapDisabledByTimeout || type == kCGEventTapDisabledByUserInput) {
        os_log(_mkeyLog, "tap disabled by %{public}s, re-enabling",
               type == kCGEventTapDisabledByTimeout ? "timeout" : "user input");
        RequestNewSession();
        CGEventTapEnable(eventTap, true);
        return event;
    }
    uint64_t start = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
    CGEventRef result = MKeyCallback(proxy, type, event, refcon);
    uint64_t elapsedMs = (clock_gettime_nsec_np(CLOCK_UPTIME_RAW) - start) / 1000000;
    if (elapsedMs >= 50) {
        os_log(_mkeyLog, "slow callback type=%d took=%llums", type, elapsedMs);
    }
    return result;
}

+(BOOL)isInited {
    return _isInited;
}

+(BOOL)initEventTap {
    if (_isInited)
        return YES;

    MKeyInit();

    eventMask = ((1 << kCGEventKeyDown) |
                 (1 << kCGEventKeyUp) |
                 (1 << kCGEventFlagsChanged) |
                 (1 << kCGEventLeftMouseDown) |
                 (1 << kCGEventRightMouseDown) |
                 (1 << kCGEventLeftMouseDragged) |
                 (1 << kCGEventRightMouseDragged));

    eventTap = CGEventTapCreate(kCGSessionEventTap,
                                kCGHeadInsertEventTap,
                                0,
                                eventMask,
                                eventTapCallback,
                                NULL);

    if (!eventTap) {
        os_log(_mkeyLog, "failed to create event tap");
        return NO;
    }
    os_log(_mkeyLog, "event tap started");

    _isInited = YES;
    _eventTapRunLoop = CFRunLoopGetCurrent();
    runLoopSource = CFMachPortCreateRunLoopSource(kCFAllocatorDefault, eventTap, 0);
    CFRunLoopAddSource(_eventTapRunLoop, runLoopSource, kCFRunLoopCommonModes);
    CGEventTapEnable(eventTap, true);
    CFRunLoopRun();

    CFRunLoopRemoveSource(_eventTapRunLoop, runLoopSource, kCFRunLoopCommonModes);
    CFRelease(runLoopSource);
    runLoopSource = nil;
    CFMachPortInvalidate(eventTap);
    CFRelease(eventTap);
    eventTap = nil;
    _eventTapRunLoop = NULL;
    os_log(_mkeyLog, "event tap stopped");
    _isInited = NO;

    return YES;
}

+(BOOL)stopEventTap {
    if (_isInited && _eventTapRunLoop) {
        CFRunLoopStop(_eventTapRunLoop);
    }
    return YES;
}

@end
