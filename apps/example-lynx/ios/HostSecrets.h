#import <Foundation/Foundation.h>

NS_ASSUME_NONNULL_BEGIN

@interface HostSecrets : NSObject
- (nullable NSString *)get:(NSString *)name error:(NSError **)error;
- (BOOL)set:(NSString *)name value:(NSString *)value error:(NSError **)error;
- (BOOL)remove:(NSString *)name error:(NSError **)error;
@end

NS_ASSUME_NONNULL_END
