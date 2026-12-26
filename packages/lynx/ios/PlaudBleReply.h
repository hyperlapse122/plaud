#import <Foundation/Foundation.h>

NS_ASSUME_NONNULL_BEGIN

/// Answers one call from JavaScript. An error wins over a value.
typedef void (^PlaudBleReply)(id _Nullable value, NSString *_Nullable error);

NS_ASSUME_NONNULL_END
