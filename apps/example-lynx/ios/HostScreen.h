#import <UIKit/UIKit.h>

#import "HostReply.h"

NS_ASSUME_NONNULL_BEGIN

@interface HostScreen : NSObject
- (instancetype)initWithView:(UIView *_Nullable (^)(void))view;
- (void)ask:(NSString *)title
    message:(NSString *)message
    actions:(NSArray<NSDictionary *> *)actions
     cancel:(NSString *)cancel
      reply:(HostReply)reply;
- (void)share:(NSURL *)file;
- (void)tick;
- (void)close;
@end

NS_ASSUME_NONNULL_END
