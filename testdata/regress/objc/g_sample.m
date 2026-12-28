#import <Foundation/Foundation.h>

@interface Bar : NSObject
- (void)doIt;
@end

@interface Foo : NSObject {
    Bar *_ivarBar;
}
@property (nonatomic, strong) Bar *bar;
- (void)run;
@end

@implementation Foo
- (void)run {
    [self.bar doIt];
    [_ivarBar doIt];
}
@end
