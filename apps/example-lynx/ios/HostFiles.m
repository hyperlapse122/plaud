#import "HostFiles.h"

#import <fcntl.h>
#import <sys/stat.h>
#import <unistd.h>

static BOOL failWithErrno(NSError **error) {
  if (error) *error = [NSError errorWithDomain:NSPOSIXErrorDomain code:errno userInfo:nil];
  return NO;
}

@implementation HostFiles {
  NSURL *_root;
}

- (instancetype)init {
  if (self = [super init]) {
    _root = [NSFileManager.defaultManager URLsForDirectory:NSApplicationSupportDirectory
                                                 inDomains:NSUserDomainMask].firstObject;
  }
  return self;
}

- (NSURL *)url:(NSString *)path {
  return [_root URLByAppendingPathComponent:path];
}

- (const char *)cPath:(NSString *)path {
  return [self url:path].fileSystemRepresentation;
}

- (NSData *)read:(NSString *)path error:(NSError **)error {
  if (![self size:path]) return nil;
  return [NSData dataWithContentsOfURL:[self url:path] options:0 error:error];
}

- (BOOL)write:(NSString *)path data:(NSData *)data error:(NSError **)error {
  NSString *partial = [path stringByAppendingString:@".partial"];
  return [self save:partial data:data flags:O_TRUNC shouldSync:YES error:error] &&
         [self move:partial to:path error:error];
}

- (BOOL)append:(NSString *)path data:(NSData *)data error:(NSError **)error {
  return [self save:path data:data flags:O_APPEND shouldSync:NO error:error];
}

- (BOOL)sync:(NSString *)path error:(NSError **)error {
  return [self save:path data:NSData.data flags:O_APPEND shouldSync:YES error:error];
}

- (NSNumber *)size:(NSString *)path {
  struct stat found;
  if (stat([self cPath:path], &found) != 0 || !S_ISREG(found.st_mode)) return nil;
  return @(found.st_size);
}

- (BOOL)move:(NSString *)from to:(NSString *)to error:(NSError **)error {
  if (![self makeParent:to error:error]) return NO;
  return rename([self cPath:from], [self cPath:to]) == 0 || failWithErrno(error);
}

- (BOOL)remove:(NSString *)path error:(NSError **)error {
  struct stat found;
  if (lstat([self cPath:path], &found) != 0) return errno == ENOENT || failWithErrno(error);
  return [NSFileManager.defaultManager removeItemAtURL:[self url:path] error:error];
}

- (NSArray<NSDictionary *> *)list:(NSString *)path error:(NSError **)error {
  if (![self isFolder:path]) return @[];
  NSArray<NSURL *> *children =
      [NSFileManager.defaultManager contentsOfDirectoryAtURL:[self url:path]
                                  includingPropertiesForKeys:@[ NSURLIsDirectoryKey ]
                                                     options:0
                                                       error:error];
  if (!children) return nil;
  NSMutableArray<NSDictionary *> *entries = [NSMutableArray array];
  for (NSURL *child in children) {
    NSNumber *isFolder = nil;
    if (![child getResourceValue:&isFolder forKey:NSURLIsDirectoryKey error:error]) return nil;
    [entries addObject:@{@"name" : child.lastPathComponent, @"isFolder" : isFolder}];
  }
  return entries;
}

- (BOOL)removeEmptyFolder:(NSString *)path error:(NSError **)error {
  if (![self isFolder:path] || rmdir([self cPath:path]) == 0) return YES;
  return errno == ENOTEMPTY || failWithErrno(error);
}

- (BOOL)isSameFile:(NSString *)a as:(NSString *)b {
  struct stat first, second;
  return stat([self cPath:a], &first) == 0 && stat([self cPath:b], &second) == 0 &&
         first.st_dev == second.st_dev && first.st_ino == second.st_ino;
}

- (BOOL)isFolder:(NSString *)path {
  struct stat found;
  return stat([self cPath:path], &found) == 0 && S_ISDIR(found.st_mode);
}

- (BOOL)makeParent:(NSString *)path error:(NSError **)error {
  return [NSFileManager.defaultManager
             createDirectoryAtURL:[self url:path].URLByDeletingLastPathComponent
      withIntermediateDirectories:YES
                       attributes:nil
                            error:error];
}

- (BOOL)save:(NSString *)path
        data:(NSData *)data
       flags:(int)flags
  shouldSync:(BOOL)shouldSync
       error:(NSError **)error {
  if (![self makeParent:path error:error]) return NO;
  int file = open([self cPath:path], O_WRONLY | O_CREAT | flags, 0600);
  if (file < 0) return failWithErrno(error);
  const uint8_t *bytes = data.bytes;
  NSUInteger used = 0;
  BOOL isSaved = YES;
  while (isSaved && used < data.length) {
    ssize_t count = write(file, bytes + used, data.length - used);
    if (count >= 0) used += (NSUInteger)count;
    else if (errno != EINTR) isSaved = failWithErrno(error);
  }
  if (isSaved && shouldSync && fsync(file) != 0) isSaved = failWithErrno(error);
  if (close(file) != 0 && isSaved) isSaved = failWithErrno(error);
  return isSaved;
}

@end
