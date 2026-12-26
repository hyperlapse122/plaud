#import <Lynx/LynxConfig.h>
#import <Lynx/LynxEnv.h>
#import <PlaudBle/PlaudBle.h>
#import <UIKit/UIKit.h>

#import "HostModule.h"
#import "PageController.h"

@interface AppDelegate : UIResponder <UIApplicationDelegate>
@property(nonatomic, strong) UIWindow *window;
@end

@implementation AppDelegate

- (BOOL)application:(UIApplication *)application
    didFinishLaunchingWithOptions:(NSDictionary<UIApplicationLaunchOptionsKey, id> *)options {
  LynxConfig *config = [[LynxConfig alloc] initWithProvider:nil];
  [config registerModule:PlaudBle.class];
  [config registerModule:HostModule.class];
  [[LynxEnv sharedInstance] prepareConfig:config];
  self.window = [[UIWindow alloc] initWithFrame:UIScreen.mainScreen.bounds];
  self.window.rootViewController = [PageController new];
  [self.window makeKeyAndVisible];
  return YES;
}

@end

int main(int argc, char *argv[]) {
  @autoreleasepool {
    return UIApplicationMain(argc, argv, nil, NSStringFromClass(AppDelegate.class));
  }
}
