#import "HostScreen.h"

@implementation HostScreen {
  UIView * (^_view)(void);
  __weak UIViewController *_shown;
}

- (instancetype)initWithView:(UIView * (^)(void))view {
  if (self = [super init]) _view = [view copy];
  return self;
}

- (void)ask:(NSString *)title
    message:(NSString *)message
    actions:(NSArray<NSDictionary *> *)actions
     cancel:(NSString *)cancel
      reply:(HostReply)reply {
  UIAlertController *alert =
      [UIAlertController alertControllerWithTitle:title
                                          message:message.length > 0 ? message : nil
                                   preferredStyle:UIAlertControllerStyleAlert];
  [actions enumerateObjectsUsingBlock:^(NSDictionary *action, NSUInteger index, BOOL *stop) {
    UIAlertActionStyle style = [action[@"isDestructive"] boolValue] ? UIAlertActionStyleDestructive
                                                                    : UIAlertActionStyleDefault;
    [alert addAction:[UIAlertAction actionWithTitle:action[@"label"]
                                              style:style
                                            handler:^(UIAlertAction *chosen) {
                                              reply(@(index), nil);
                                            }]];
  }];
  [alert addAction:[UIAlertAction actionWithTitle:cancel
                                            style:UIAlertActionStyleCancel
                                          handler:^(UIAlertAction *chosen) {
                                            reply(nil, nil);
                                          }]];
  [self show:alert];
}

- (void)share:(NSURL *)file {
  UIActivityViewController *sheet =
      [[UIActivityViewController alloc] initWithActivityItems:@[ file ] applicationActivities:nil];
  // An iPad shows the sheet next to a view.
  UIView *view = _view();
  sheet.popoverPresentationController.sourceView = view;
  sheet.popoverPresentationController.sourceRect =
      CGRectMake(CGRectGetMidX(view.bounds), CGRectGetMidY(view.bounds), 0, 0);
  sheet.popoverPresentationController.permittedArrowDirections = 0;
  [self show:sheet];
}

- (void)tick {
  [[UISelectionFeedbackGenerator new] selectionChanged];
}

- (void)close {
  [_shown dismissViewControllerAnimated:NO completion:nil];
}

- (void)show:(UIViewController *)controller {
  UIViewController *top = _view().window.rootViewController;
  while (top.presentedViewController && !top.presentedViewController.isBeingDismissed) {
    top = top.presentedViewController;
  }
  [top presentViewController:controller animated:YES completion:nil];
  _shown = controller;
}

@end
