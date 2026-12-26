#import "HostModule.h"

#import <Lynx/LynxView.h>

#import "HostFiles.h"
#import "HostPlayer.h"
#import "HostScreen.h"
#import "HostSecrets.h"

typedef id _Nullable (^HostWork)(NSError **error);

static NSString *json(NSString *name, id value) {
  NSData *data = [NSJSONSerialization dataWithJSONObject:@{name : value ?: NSNull.null}
                                                 options:0
                                                   error:nil];
  return [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding];
}

static NSString *answer(id value, NSError *error) {
  return error ? json(@"error", error.localizedDescription) : json(@"value", value);
}

@implementation HostModule {
  dispatch_queue_t _disk;
  HostFiles *_files;
  HostSecrets *_secrets;
  HostPlayer *_player;
  HostScreen *_screen;
}

+ (NSString *)name {
  return @"PlaudExample";
}

+ (NSDictionary<NSString *, NSString *> *)methodLookup {
  return @{
    @"call" : NSStringFromSelector(@selector(call:args:callback:)),
    @"read" : NSStringFromSelector(@selector(read:callback:)),
    @"write" : NSStringFromSelector(@selector(write:data:callback:)),
    @"append" : NSStringFromSelector(@selector(append:data:callback:)),
  };
}

- (instancetype)initWithLynxContext:(LynxContext *)context {
  if (self = [super init]) {
    _disk = dispatch_queue_create("dev.h82.plaud.example.lynx.disk", DISPATCH_QUEUE_SERIAL);
    _files = [HostFiles new];
    _secrets = [HostSecrets new];
    _player = [HostPlayer new];
    __weak LynxContext *weakContext = context;
    _screen = [[HostScreen alloc] initWithView:^UIView * {
      return [weakContext getLynxView];
    }];
  }
  return self;
}

- (instancetype)initWithLynxContext:(LynxContext *)context WithParam:(id)param {
  return [self initWithLynxContext:context];
}

- (void)destroy {
  HostPlayer *player = _player;
  HostScreen *screen = _screen;
  dispatch_async(dispatch_get_main_queue(), ^{
    [player close];
    [screen close];
  });
}

- (void)call:(NSString *)method args:(NSString *)json callback:(LynxCallbackBlock)callback {
  NSError *error = nil;
  NSArray *args =
      [NSJSONSerialization JSONObjectWithData:[json dataUsingEncoding:NSUTF8StringEncoding]
                                      options:0
                                        error:&error];
  if (!args) {
    callback(answer(nil, error));
    return;
  }
  HostWork work = [self diskWork:method args:args];
  if (work) {
    dispatch_async(_disk, ^{
      NSError *workError = nil;
      id value = work(&workError);
      callback(answer(value, workError));
    });
    return;
  }
  dispatch_async(dispatch_get_main_queue(), ^{
    [self callOnMain:method args:args callback:callback];
  });
}

- (void)read:(NSString *)path callback:(LynxCallbackBlock)callback {
  HostFiles *files = _files;
  dispatch_async(_disk, ^{
    NSError *error = nil;
    NSData *data = [files read:path error:&error];
    if (error) callback(error.localizedDescription);
    else callback(data ?: (id)NSNull.null);
  });
}

- (void)write:(NSString *)path data:(NSData *)data callback:(LynxCallbackBlock)callback {
  HostFiles *files = _files;
  [self finish:callback
          work:^id(NSError **error) {
            [files write:path data:data ?: NSData.data error:error];
            return nil;
          }];
}

- (void)append:(NSString *)path data:(NSData *)data callback:(LynxCallbackBlock)callback {
  HostFiles *files = _files;
  [self finish:callback
          work:^id(NSError **error) {
            [files append:path data:data ?: NSData.data error:error];
            return nil;
          }];
}

- (void)finish:(LynxCallbackBlock)callback work:(HostWork)work {
  dispatch_async(_disk, ^{
    NSError *error = nil;
    work(&error);
    callback(error ? error.localizedDescription : (id)NSNull.null);
  });
}

- (nullable HostWork)diskWork:(NSString *)method args:(NSArray *)args {
  HostFiles *files = _files;
  HostSecrets *secrets = _secrets;
  NSDictionary<NSString *, HostWork> *works = @{
    @"size" : ^id(NSError **error) {
      return [files size:args[0]];
    },
    @"sync" : ^id(NSError **error) {
      [files sync:args[0] error:error];
      return nil;
    },
    @"move" : ^id(NSError **error) {
      [files move:args[0] to:args[1] error:error];
      return nil;
    },
    @"remove" : ^id(NSError **error) {
      [files remove:args[0] error:error];
      return nil;
    },
    @"list" : ^id(NSError **error) {
      return [files list:args[0] error:error];
    },
    @"removeEmptyFolder" : ^id(NSError **error) {
      [files removeEmptyFolder:args[0] error:error];
      return nil;
    },
    @"removeFolder" : ^id(NSError **error) {
      [files remove:args[0] error:error];
      return nil;
    },
    @"isSameFile" : ^id(NSError **error) {
      return @([files isSameFile:args[0] as:args[1]]);
    },
    @"getSecret" : ^id(NSError **error) {
      return [secrets get:args[0] error:error];
    },
    @"setSecret" : ^id(NSError **error) {
      [secrets set:args[0] value:args[1] error:error];
      return nil;
    },
    @"removeSecret" : ^id(NSError **error) {
      [secrets remove:args[0] error:error];
      return nil;
    },
  };
  return works[method];
}

- (void)callOnMain:(NSString *)method args:(NSArray *)args callback:(LynxCallbackBlock)callback {
  HostReply reply = ^(id value, NSError *error) {
    callback(answer(value, error));
  };
  if ([method isEqualToString:@"ask"]) {
    [_screen ask:args[0] message:args[1] actions:args[2] cancel:args[3] reply:reply];
  } else if ([method isEqualToString:@"share"]) {
    [_screen share:[_files url:args[0]]];
    reply(nil, nil);
  } else if ([method isEqualToString:@"tick"]) {
    [_screen tick];
    reply(nil, nil);
  } else if ([method isEqualToString:@"openPlayer"]) {
    [_player open:[_files url:args[0]] reply:reply];
  } else if ([method isEqualToString:@"startPlayer"]) {
    [_player start:reply];
  } else if ([method isEqualToString:@"pausePlayer"]) {
    [_player pause:reply];
  } else if ([method isEqualToString:@"seekPlayer"]) {
    [_player seek:[args[0] doubleValue] reply:reply];
  } else if ([method isEqualToString:@"setPlayerSpeed"]) {
    [_player setSpeed:[args[0] floatValue] reply:reply];
  } else if ([method isEqualToString:@"playerStatus"]) {
    [_player status:reply];
  } else if ([method isEqualToString:@"closePlayer"]) {
    [_player close];
    reply(nil, nil);
  } else {
    callback(json(@"error", [@"Unknown method " stringByAppendingString:method]));
  }
}

@end
