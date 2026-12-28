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
    N