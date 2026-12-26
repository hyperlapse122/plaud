#import "PageController.h"

#import <Lynx/LynxView.h>
#import <Lynx/LynxViewClient.h>

@interface PageController () <LynxViewLifecycle>
@end

@implementation PageController {
  LynxView *_page;
  CGFloat _keyboardHeight;
}

- (void)viewDidLoad {
  [super viewDidLoad];
  self.view.backgroundColor = [UIColor colorWithDynamicProvider:^(UITraitCollection *traits) {
    return traits.userInterfaceStyle == UIUserInterfaceStyleDark
               ? [UIColor colorWithRed:0x0f / 255.0 green:0x0f / 255.0 blue:0x12 / 255.0 alpha:1]
               : [UIColor colorWithRed:0xf2 / 255.0 green:0xf2 / 255.0 blue:0xf6 / 255.0 alpha:1];
  }];
  CGSize size = self.view.bounds.size;
  CGFloat fontScale = [self fontScale];
  _page = [[LynxView alloc] initWithBuilderBlock:^(LynxViewBuilder *builder) {
    builder.screenSize = size;
    builder.fontScale = fontScale;
  }];
  _page.layoutWidthMode = LynxViewSizeModeExact;
  _page.layoutHeightMode = LynxViewSizeModeExact;
  _page.preferredLayoutWidth = size.width;
  _page.preferredLayoutHeight = size.height;
  _page.frame = self.view.bounds;
  [_page addLifecycleClient:self];
  [self.view addSubview:_page];

  NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
  [center addObserver:self
             selector:@selector(moveKeyboard:)
                 name:UIKeyboardWillChangeFrameNotification
               object:nil];
  [center addObserver:self
             selector:@selector(updatePhoneSettings)
                 name:UIAccessibilityReduceMotionStatusDidChangeNotification
               object:nil];
  [center addObserver:self
             selector:@selector(enterForeground)
                 name:UIApplicationWillEnterForegroundNotification
               object:nil];

  NSString *path = [NSBundle.mainBundle pathForResource:@"main.lynx" ofType:@"bundle"];
  NSData *content = path ? [NSData dataWithContentsOfFile:path] : nil;
  NSAssert(content, @"The page is missing. Run `pnpm build` first.");
  [self updatePhoneSettings];
  [_page loadTemplate:content withURL:@"main.lynx.bundle"];
}

- (void)viewDidLayoutSubviews {
  [super viewDidLayoutSubviews];
  CGRect bounds = self.view.bounds;
  UIEdgeInsets safe = self.view.safeAreaInsets;
  _page.frame = CGRectMake(safe.left, 0, bounds.size.width - safe.left - safe.right,
                           bounds.size.height - _keyboardHeight);
  [_page updateViewportWithPreferredLayoutWidth:_page.frame.size.width
                          preferredLayoutHeight:_page.frame.size.height];
}

- (void)viewSafeAreaInsetsDidChange {
  [super viewSafeAreaInsetsDidChange];
  [self.view setNeedsLayout];
  [self updatePhoneSettings];
}

- (void)traitCollectionDidChange:(UITraitCollection *)previous {
  [super traitCollectionDidChange:previous];
  [_page updateFontScale:[self fontScale]];
  [self updatePhoneSettings];
}

- (void)moveKeyboard:(NSNotification *)notification {
  CGRect screenFrame = [notification.userInfo[UIKeyboardFrameEndUserInfoKey] CGRectValue];
  CGRect frame = [self.view convertRect:screenFrame fromView:nil];
  _keyboardHeight = MAX(0, CGRectGetMaxY(self.view.bounds) - CGRectGetMinY(frame));
  [self.view setNeedsLayout];
  [self updatePhoneSettings];
}

- (void)enterForeground {
  [self updatePhoneSettings];
  [_page sendGlobalEvent:@"foreground" withParams:@[]];
}

- (void)updatePhoneSettings {
  UIEdgeInsets safe = self.view.safeAreaInsets;
  [_page updateGlobalPropsWithDictionary:@{
    @"platform" : @"ios",
    @"language" : NSLocale.preferredLanguages.firstObject ?: @"en",
    @"isDark" : @(self.traitCollection.userInterfaceStyle == UIUserInterfaceStyleDark),
    @"reduceMotion" : @(UIAccessibilityIsReduceMotionEnabled()),
    @"insetTop" : @(safe.top),
    @"insetBottom" : @(_keyboardHeight > 0 ? 0 : safe.bottom),
  }];
}

- (CGFloat)fontScale {
  return [UIFontMetrics.defaultMetrics scaledValueForValue:100
                             compatibleWithTraitCollection:self.traitCollection] / 100;
}

- (void)lynxView:(LynxView *)view didRecieveError:(NSError *)error {
  NSLog(@"PlaudExample %@", error);
}

@end
