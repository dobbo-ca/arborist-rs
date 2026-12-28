#import <Foundation/Foundation.h>
#import "Sample.h"
@import UIKit;
#define MAX_COUNT 10
#define SQUARE(x) ((x) * (x))

typedef NS_ENUM(NSInteger, Shade) { ShadeLight = 0, ShadeDark };
typedef void (^Handler)(NSError *_Nullable error);
struct point { int x, y; };

NS_ASSUME_NONNULL_BEGIN
@class Engine;
@protocol Drivable <NSObject>
@required
- (void)drive;
@optional
+ (instancetype)shared;
@end

@interface Car : NSObject <Drivable> {
    Engine *_engine;
    int count;
}
@property (nonatomic, strong, readonly) Engine *engine;
@property (copy) NSArray<NSString *> *names;
- (instancetype)initWithEngine:(Engine *)engine name:(NSString *)name NS_DESIGNATED_INITIALIZER;
@end

@interface Car (Racing)
- (void)race;
@end
NS_ASSUME_NONNULL_END

@implementation Car
@synthesize engine = _engine;
@dynamic names;

- (instancetype)initWithEngine:(Engine *)engine name:(NSString *)name {
    if ((self = [super init])) {
        _engine = engine;
    }
    return self;
}

- (void)drive {
    [self.engine start];
    [_engine setRPM:1000 gear:2];
    __weak typeof(self) weakSelf = self;
    Handler h = ^(NSError *error) { [weakSelf race]; };
    NSArray *a = @[@1, @"two", @{@"k": @YES}, @(1 + 2)];
    for (NSString *n in a) { NSLog(@"%@", n); }
    @autoreleasepool { @synchronized(self) { h(nil); } }
    @try { @throw [NSException new]; }
    @catch (NSException *e) { }
    @finally { }
    SEL s = @selector(initWithEngine:name:);
    Protocol *p = @protocol(Drivable);
    const char *t = @encode(int);
    if (@available(iOS 13.0, *)) { }
}

+ (instancetype)shared {
    static Car *car;
    static dispatch_once_t once;
    dispatch_once(&once, ^{ car = [[Car alloc] init]; });
    return car;
}
@end

static int add(int a, int b) { return a + b; }
int main(int argc, const char *argv[]) {
    switch (argc) { case 1: break; default: return add(argc, MAX_COUNT); }
    return SQUARE(argc) > 0 ? 0 : 1;
}
