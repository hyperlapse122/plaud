#import "PlaudBle.h"

#import <CoreBluetooth/CoreBluetooth.h>

#import "PlaudBleConnection.h"

@interface PlaudBle () <CBCentralManagerDelegate>
@end

@implementation PlaudBle {
  dispatch_queue_t _queue;
  CBCentralManager *_central;
  NSMutableDictionary<NSString *, CBPeripheral *> *_peripherals;
  NSMutableDictionary<NSString *, PlaudBleConnection *> *_connections;
  NSMutableArray<PlaudBleReply> *_accessReplies;
  NSMutableArray<NSDictionary *> *_events;
  PlaudBleReply _eventReply;
}

+ (NSString *)name {
  return @"PlaudBle";
}

+ (NSDictionary<NSString *, NSString *> *)methodLookup {
  return @{@"call" : NSStringFromSelector(@selector(call:args:callback:))};
}

- (instancetype)init {
  if (self = [super init]) {
    _queue = dispatch_queue_create("dev.h82.plaud.lynx", DISPATCH_QUEUE_SERIAL);
    _peripherals = [NSMutableDictionary dictionary];
    _connections = [NSMutableDictionary dictionary];
    _accessReplies = [NSMutableArray array];
    _events = [NSMutableArray array];
  }
  return self;
}

- (instancetype)initWithParam:(id)param {
  return [self init];
}

- (void)dealloc {
  for (PlaudBleConnection *connection in _connections.allValues) {
    [_central cancelPeripheralConnection:connection.peripheral];
  }
}

- (void)call:(NSString *)method args:(NSString *)args callback:(LynxCallbackBlock)callback {
  PlaudBleReply reply = ^(id value, NSString *error) {
    NSDictionary *answer = error ? @{@"error" : error} : @{@"value" : value ?: NSNull.null};
    NSData *data = [NSJSONSerialization dataWithJSONObject:answer options:0 error:nil];
    callback([[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding]);
  };
  NSArray *values = [NSJSONSerialization JSONObjectWithData:[args dataUsingEncoding:NSUTF8StringEncoding]
                                                    options:0
                                                      error:nil];
  dispatch_async(_queue, ^{
    [self run:method args:values reply:reply];
  });
}

- (void)run:(NSString *)method args:(NSArray *)args reply:(PlaudBleReply)reply {
  if ([method isEqualToString:@"requestAccess"]) {
    [self requestAccess:reply];
  } else if ([method isEqualToString:@"startScan"]) {
    if (_central.state != CBManagerStatePoweredOn) {
      reply(nil, @"Bluetooth is off");
      return;
    }
    // A new scan reports known devices again.
    [_central stopScan];
    [_central scanForPeripheralsWithServices:nil options:nil];
    reply(nil, nil);
  } else if ([method isEqualToString:@"stopScan"]) {
    if (_central.state == CBManagerStatePoweredOn) [_central stopScan];
    reply(nil, nil);
  } else if ([method isEqualToString:@"nextEvents"]) {
    _eventReply = [reply copy];
    [self sendEvents];
  } else if ([method isEqualToString:@"connect"]) {
    [self connect:args[0] timeout:[args[1] doubleValue] / 1000 reply:reply];
  } else if ([method isEqualToString:@"disconnect"]) {
    [self disconnect:args[0] reply:reply];
  } else if (_connections[args[0]]) {
    [_connections[args[0]] run:method args:args reply:reply];
  } else {
    reply(nil, @"The device is not connected");
  }
}

#pragma mark - State

/// The system asks for the permission when the first central manager appears.
- (void)requestAccess:(PlaudBleReply)reply {
  if (!_central) _central = [[CBCentralManager alloc] initWithDelegate:self queue:_queue];
  if (self.state) {
    reply(self.state, nil);
  } else {
    [_accessReplies addObject:[reply copy]];
  }
}

/// Nil while the system still starts Bluetooth or waits for the person.
- (NSString *)state {
  switch (_central.state) {
    case CBManagerStatePoweredOn:
      return @"on";
    case CBManagerStatePoweredOff:
      return @"off";
    case CBManagerStateUnauthorized:
      return @"denied";
    case CBManagerStateUnsupported:
      return @"missing";
    default:
      return nil;
  }
}

- (void)centralManagerDidUpdateState:(CBCentralManager *)central {
  if (central.state != CBManagerStatePoweredOn) {
    for (NSString *identifier in _connections.allKeys) [self lose:identifier error:@"Bluetooth is off"];
  }
  NSString *state = self.state;
  if (!state) return;
  for (PlaudBleReply reply in _accessReplies) reply(state, nil);
  [_accessReplies removeAllObjects];
  [self emit:@{@"type" : @"state", @"state" : state}];
}

#pragma mark - Scan

- (void)centralManager:(CBCentralManager *)central
    didDiscoverPeripheral:(CBPeripheral *)peripheral
        advertisementData:(NSDictionary<NSString *, id> *)advertisement
                     RSSI:(NSNumber *)rssi {
  NSData *data = advertisement[CBAdvertisementDataManufacturerDataKey];
  if (!data) return;
  NSString *identifier = peripheral.identifier.UUIDString;
  _peripherals[identifier] = peripheral;
  [self emit:@{
    @"type" : @"device",
    @"id" : identifier,
    @"data" : [data base64EncodedStringWithOptions:0]
  }];
}

#pragma mark - Connection

- (void)connect:(NSString *)identifier timeout:(NSTimeInterval)timeout reply:(PlaudBleReply)reply {
  if (_central.state != CBManagerStatePoweredOn) {
    reply(nil, @"Bluetooth is off");
    return;
  }
  if (_connections[identifier]) {
    reply(nil, @"The device is already connected");
    return;
  }
  NSUUID *uuid = [[NSUUID alloc] initWithUUIDString:identifier];
  CBPeripheral *peripheral = _peripherals[identifier];
  if (!peripheral && uuid) {
    peripheral = [_central retrievePeripheralsWithIdentifiers:@[ uuid ]].firstObject;
  }
  if (!peripheral) {
    reply(nil, @"The device is unknown");
    return;
  }
  __weak typeof(self) weakSelf = self;
  PlaudBleConnection *connection = [[PlaudBleConnection alloc]
      initWithPeripheral:peripheral
                 onValue:^(NSNumber *subscription, NSData *data) {
                   [weakSelf emit:@{
                     @"type" : @"value",
                     @"subscription" : subscription,
                     @"data" : [data base64EncodedStringWithOptions:0]
                   }];
                 }];
  connection.connectReply = reply;
  _connections[identifier] = connection;
  [_central connectPeripheral:peripheral options:nil];

  __weak PlaudBleConnection *weakConnection = connection;
  dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(timeout * NSEC_PER_SEC)), _queue, ^{
    typeof(self) strongSelf = weakSelf;
    if (!strongSelf || !weakConnection.connectReply) return;
    [strongSelf->_central cancelPeripheralConnection:peripheral];
    [strongSelf lose:identifier error:@"The connection attempt took too long"];
  });
}

- (void)disconnect:(NSString *)identifier reply:(PlaudBleReply)reply {
  PlaudBleConnection *connection = _connections[identifier];
  if (!connection) {
    reply(nil, nil);
    return;
  }
  connection.isOpen = NO;
  connection.disconnectReply = reply;
  [connection failOpenCalls:@"The connection is closed"];
  [_central cancelPeripheralConnection:connection.peripheral];
}

/// Ends a connection and reports the loss, unless the app itself asked for the end.
- (void)lose:(NSString *)identifier error:(NSString *)error {
  PlaudBleConnection *connection = _connections[identifier];
  if (!connection) return;
  [_connections removeObjectForKey:identifier];
  [connection failOpenCalls:error];
  if (connection.disconnectReply) {
    connection.disconnectReply(nil, nil);
  } else if (connection.isOpen) {
    [self emit:@{@"type" : @"disconnected", @"id" : identifier, @"error" : error}];
  }
}

- (void)centralManager:(CBCentralManager *)central didConnectPeripheral:(CBPeripheral *)peripheral {
  PlaudBleConnection *connection = _connections[peripheral.identifier.UUIDString];
  PlaudBleReply reply = connection.connectReply;
  if (!reply) return;
  connection.connectReply = nil;
  connection.isOpen = YES;
  // The system chooses the MTU by itself.
  reply(@{@"canRequestMtu" : @NO}, nil);
}

- (void)centralManager:(CBCentralManager *)central
    didFailToConnectPeripheral:(CBPeripheral *)peripheral
                         error:(NSError *)error {
  [self lose:peripheral.identifier.UUIDString
       error:error.localizedDescription ?: @"The connection failed"];
}

- (void)centralManager:(CBCentralManager *)central
    didDisconnectPeripheral:(CBPeripheral *)peripheral
                      error:(NSError *)error {
  [self lose:peripheral.identifier.UUIDString
       error:error.localizedDescription ?: @"The device ended the connection"];
}

#pragma mark - Events

- (void)emit:(NSDictionary *)event {
  [_events addObject:event];
  [self sendEvents];
}

- (void)sendEvents {
  if (!_eventReply || _events.count == 0) return;
  PlaudBleReply reply = _eventReply;
  NSArray *batch = [_events copy];
  _eventReply = nil;
  [_events removeAllObjects];
  reply(batch, nil);
}

@end
