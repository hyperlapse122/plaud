#import "HostPlayer.h"

#import <AVFoundation/AVFoundation.h>

static NSError *failure(NSString *message) {
  return [NSError errorWithDomain:@"PlaudExample"
                             code:0
                         userInfo:@{NSLocalizedDescriptionKey : message}];
}

@implementation HostPlayer {
  /// Pauses by itself for a call and for unplugged headphones.
  AVPlayer *_player;
  float _speed;
  NSUInteger _openCount;
}

- (void)open:(NSURL *)file reply:(HostReply)reply {
  [self close];
  NSUInteger openCount = _openCount;
  AVURLAsset *asset = [AVURLAsset assetWithURL:file];
  [asset loadValuesAsynchronouslyForKeys:@[ @"playable", @"duration" ]
                       completionHandler:^{
    dispatch_async(dispatch_get_main_queue(), ^{
      if (openCount != self->_openCount) {
        reply(nil, failure(@"Another call closed the file"));
        return;
      }
      if (!asset.isPlayable) {
        reply(nil, failure(@"The phone cannot play the file"));
        return;
      }
      AVPlayerItem *item = [AVPlayerItem playerItemWithAsset:asset];
      item.audioTimePitchAlgorithm = AVAudioTimePitchAlgorithmTimeDomain;
      self->_player = [AVPlayer playerWithPlayerItem:item];
      self->_speed = 1;
      [self status:reply];
    });
  }];
}

- (void)start:(HostReply)reply {
  AVAudioSession *session = AVAudioSession.sharedInstance;
  NSError *error = nil;
  if (![session setCategory:AVAudioSessionCategoryPlayback
                       mode:AVAudioSessionModeSpokenAudio
                    options:0
                      error:&error] ||
      ![session setActive:YES error:&error]) {
    reply(nil, error);
    return;
  }
  AVPlayer *player = _player;
  if (CMTimeCompare(player.currentTime, player.currentItem.duration) < 0) {
    player.rate = _speed;
    [self status:reply];
    return;
  }
  [player seekToTime:kCMTimeZero
      toleranceBefore:kCMTimeZero
       toleranceAfter:kCMTimeZero
    completionHandler:^(BOOL isFinished) {
      dispatch_async(dispatch_get_main_queue(), ^{
        if (player == self->_player) player.rate = self->_speed;
        [self status:reply];
      });
    }];
}

- (void)pause:(HostReply)reply {
  [_player pause];
  [self status:reply];
}

- (void)seek:(double)seconds reply:(HostReply)reply {
  if (!_player) {
    [self status:reply];
    return;
  }
  [_player seekToTime:CMTimeMakeWithSeconds(seconds, 1000)
      toleranceBefore:kCMTimeZero
       toleranceAfter:kCMTimeZero
    completionHandler:^(BOOL isFinished) {
      dispatch_async(dispatch_get_main_queue(), ^{
        [self status:reply];
      });
    }];
}

- (void)setSpeed:(float)speed reply:(HostReply)reply {
  _speed = speed;
  // A new rate would start a paused player.
  if (_player.rate > 0) _player.rate = speed;
  [self status:reply];
}

- (void)status:(HostReply)reply {
  if (!_player) {
    reply(nil, failure(@"No file is open"));
    return;
  }
  reply(@{
    @"position" : @(CMTimeGetSeconds(_player.currentTime)),
    @"isPlaying" : @(_player.rate > 0),
  }, nil);
}

- (void)close {
  _openCount += 1;
  if (!_player) return;
  [_player pause];
  _player = nil;
  [AVAudioSession.sharedInstance setActive:NO
                               withOptions:AVAudioSessionSetActiveOptionNotifyOthersOnDeactivation
                                     error:nil];
}

@end
