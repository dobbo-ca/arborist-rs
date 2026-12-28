#import <Foundation/Foundation.h>
NS_ASSUME_NONNULL_BEGIN
typedef NS_OPTIONS(NSUInteger, Flags) {
    FlagA NS_SWIFT_NAME(a) = 1 << 0,
    FlagB API_AVAILABLE(ios(13.0)) = 1 << 1,
};
@interface NSString (Trim)
@property (nonatomic, readonly, getter=isBlank) BOOL blank;
- (NSString *)trimmed;
@end
NS_ASSUME_NONNULL_END
