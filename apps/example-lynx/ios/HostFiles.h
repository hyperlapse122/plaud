#import <Foundation/Foundation.h>

NS_ASSUME_NONNULL_BEGIN

@interface HostFiles : NSObject
- (NSURL *)url:(NSString *)path;
- (nullable NSData *)read:(NSString *)path error:(NSError **)error;
- (BOOL)write:(NSString *)path data:(NSData *)data error:(NSError **)error;
- (BOOL)append:(NSString *)path data:(NSData *)data error:(NSError **)error;
- (BOOL)sync:(NSString *)path error:(NSError **)error;
- (nullable NSNumber *)size:(NSString *)path;
- (BOOL)move:(NSString *)from to:(NSString *)to error:(NSError **)error;
- (BOOL)remove:(NSString *)path error:(NSError **)error;
- (nullable NSArray<NSDictionary *> *)list:(NSString *)path error:(NSError **)error;
- (BOOL)removeEmptyFolder:(NSString *)path error:(NSError **)error;
- (BOOL)isSameFile:(NSString *)a as:(NSString *)b;
@end

NS_ASSUME_NONNULL_END
