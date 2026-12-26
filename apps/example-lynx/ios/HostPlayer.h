#import "HostReply.h"

NS_ASSUME_NONNULL_BEGIN

@interface HostPlayer : NSObject
- (void)open:(NSURL *)file reply:(HostReply)reply;
- (void)start:(HostReply)reply;
- (void)pause:(HostReply)reply;
- (void)seek:(double)seconds reply:(HostReply)reply;
- (void)setSpeed:(float)speed reply:(HostReply)reply;
- (void)status:(HostReply)reply;
- (void)close;
@end

NS_ASSUME_NONNULL_END
