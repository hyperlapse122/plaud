#import <CoreBluetooth/CoreBluetooth.h>

#import "PlaudBleReply.h"

NS_ASSUME_NONNULL_BEGIN

/// The operations of one connected device, one at a time. All calls belong to the queue of the central manager.
@interface PlaudBleConnection : NSObject <CBPeripheralDelegate>

@property(nonatomic, readonly) CBPeripheral *peripheral;
@property(nonatomic) BOOL isOpen;
@property(nonatomic, copy, nullable) PlaudBleReply connectReply;
@property(nonatomic, copy, nullable) PlaudBleReply disconnectReply;

- (instancetype)initWithPeripheral:(CBPeripheral *)peripheral
                           onValue:(void (^)(NSNumber *subscription, NSData *data))onValue;
- (void)run:(NSString *)method args:(NSArray *)args reply:(PlaudBleReply)reply;
- (void)failOpenCalls:(NSString *)error;

@end

NS_ASSUME_NONNULL_END
