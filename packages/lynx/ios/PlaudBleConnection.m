#import "PlaudBleConnection.h"

@implementation PlaudBleConnection {
  void (^_onValue)(NSNumber *, NSData *);
  NSMapTable<CBCharacteristic *, NSNumber *> *_subscriptions;
  PlaudBleReply _operation;
  NSUInteger _servicesToDiscover;
}

- (instancetype)initWithPeripheral:(CBPeripheral *)peripheral
                           onValue:(void (^)(NSNumber *, NSData *))onValue {
  if (self = [super init]) {
    _peripheral = peripheral;
    _onValue = [onValue copy];
    _subscriptions = [NSMapTable strongToStrongObjectsMapTable];
    peripheral.delegate = self;
  }
  return self;
}

- (void)run:(NSString *)method args:(NSArray *)args reply:(PlaudBleReply)reply {
  if (!_isOpen || _operation) {
    reply(nil, @"Another operation is running");
    return;
  }
  _operation = [reply copy];
  if ([method isEqualToString:@"discover"]) {
    [_peripheral discoverServices:nil];
    return;
  }
  CBCharacteristic *characteristic = [self characteristicOf:args];
  if (!characteristic) {
    [self finish:nil error:@"The device lacks a characteristic"];
  } else if ([method isEqualToString:@"write"]) {
    NSData *data = [[NSData alloc] initWithBase64EncodedString:args[3] options:0];
    [_peripheral writeValue:data
          forCharacteristic:characteristic
                       type:CBCharacteristicWriteWithResponse];
  } else if ([method isEqualToString:@"subscribe"]) {
    [_subscriptions setObject:args[3] forKey:characteristic];
    [_peripheral setNotifyValue:YES forCharacteristic:characteristic];
  } else if ([method isEqualToString:@"unsubscribe"]) {
    [_subscriptions removeObjectForKey:characteristic];
    [_peripheral setNotifyValue:NO forCharacteristic:characteristic];
  } else {
    [self finish:nil error:[@"Unknown method " stringByAppendingString:method]];
  }
}

- (void)failOpenCalls:(NSString *)error {
  PlaudBleReply connectReply = _connectReply;
  _connectReply = nil;
  if (connectReply) connectReply(nil, error);
  [self finish:nil error:error];
}

- (void)finish:(id)value error:(NSString *)error {
  PlaudBleReply reply = _operation;
  _operation = nil;
  if (reply) reply(value, error);
}

- (CBCharacteristic *)characteristicOf:(NSArray *)args {
  CBUUID *serviceId = [CBUUID UUIDWithString:args[1]];
  CBUUID *characteristicId = [CBUUID UUIDWithString:args[2]];
  for (CBService *service in _peripheral.services) {
    if (![service.UUID isEqual:serviceId]) continue;
    for (CBCharacteristic *characteristic in service.characteristics) {
      if ([characteristic.UUID isEqual:characteristicId]) return characteristic;
    }
  }
  return nil;
}

#pragma mark - CBPeripheralDelegate

- (void)peripheral:(CBPeripheral *)peripheral didDiscoverServices:(NSError *)error {
  _servicesToDiscover = peripheral.services.count;
  if (error || _servicesToDiscover == 0) {
    [self finish:nil error:error.localizedDescription];
    return;
  }
  for (CBService *service in peripheral.services) {
    [peripheral discoverCharacteristics:nil forService:service];
  }
}

- (void)peripheral:(CBPeripheral *)peripheral
    didDiscoverCharacteristicsForService:(CBService *)service
                                   error:(NSError *)error {
  if (_servicesToDiscover == 0) return;
  _servicesToDiscover = error ? 0 : _servicesToDiscover - 1;
  if (_servicesToDiscover == 0) [self finish:nil error:error.localizedDescription];
}

- (void)peripheral:(CBPeripheral *)peripheral
    didWriteValueForCharacteristic:(CBCharacteristic *)characteristic
                             error:(NSError *)error {
  [self finish:nil error:error.localizedDescription];
}

- (void)peripheral:(CBPeripheral *)peripheral
    didUpdateNotificationStateForCharacteristic:(CBCharacteristic *)characteristic
                                          error:(NSError *)error {
  [self finish:nil error:error.localizedDescription];
}

- (void)peripheral:(CBPeripheral *)peripheral
    didUpdateValueForCharacteristic:(CBCharacteristic *)characteristic
                              error:(NSError *)error {
  NSNumber *subscription = [_subscriptions objectForKey:characteristic];
  if (subscription && !error && characteristic.value) _onValue(subscription, characteristic.value);
}

@end
