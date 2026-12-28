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
@p