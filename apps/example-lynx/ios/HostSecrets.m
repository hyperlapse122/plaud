#import "HostSecrets.h"

#import <Security/Security.h>

static BOOL check(OSStatus status, NSError **error) {
  if (status == errSecSuccess) return YES;
  if (error) *error = [NSError errorWithDomain:NSOSStatusErrorDomain code:status userInfo:nil];
  return NO;
}

@implementation HostSecrets

- (NSMutableDictionary *)query:(NSString *)name {
  return [@{
    (__bridge id)kSecClass : (__bridge id)kSecClassGenericPassword,
    (__bridge id)kSecAttrService : @"secrets",
    (__bridge id)kSecAttrAccount : name,
  } mutableCopy];
}

- (NSString *)get:(NSString *)name error:(NSError **)error {
  NSMutableDictionary *query = [self query:name];
  query[(__bridge id)kSecReturnData] = @YES;
  CFTypeRef found = NULL;
  OSStatus status = SecItemCopyMatching((__bridge CFDictionaryRef)query, &found);
  if (status == errSecItemNotFound || !check(status, error)) return nil;
  return [[NSString alloc] initWithData:CFBridgingRelease(found) encoding:NSUTF8StringEncoding];
}

- (BOOL)set:(NSString *)name value:(NSString *)value error:(NSError **)error {
  NSMutableDictionary *query = [self query:name];
  NSDictionary *content = @{
    (__bridge id)kSecValueData : [value dataUsingEncoding:NSUTF8StringEncoding],
    // The app also reads them while it works in the background with a locked screen.
    (__bridge id)kSecAttrAccessible : (__bridge id)kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
  };
  OSStatus status =
      SecItemUpdate((__bridge CFDictionaryRef)query, (__bridge CFDictionaryRef)content);
  if (status == errSecItemNotFound) {
    [query addEntriesFromDictionary:content];
    status = SecItemAdd((__bridge CFDictionaryRef)query, NULL);
  }
  return check(status, error);
}

- (BOOL)remove:(NSString *)name error:(NSError **)error {
  OSStatus status = SecItemDelete((__bridge CFDictionaryRef)[self query:name]);
  return status == errSecItemNotFound || check(status, error);
}

@end
