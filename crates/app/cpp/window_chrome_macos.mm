#include "window_chrome.h"

#include <QtCore/QPointer>
#include <QtGui/QWindow>
#include <QtQml/QQmlApplicationEngine>

#import <AppKit/AppKit.h>

// AppKit objects here are owned under ARC only (build.rs sets -fobjc-arc).
#if !__has_feature(objc_arc)
#error "build with -fobjc-arc"
#endif

// The title bar stays over the app's content and shows only its buttons: the title text is hidden
// while the window has Qt::ExpandedClientAreaHint.
static QPointer<QWindow> mainWindow;

void hyperbox_app_window_chrome_follow(QQmlApplicationEngine &engine)
{
    mainWindow = qobject_cast<QWindow *>(engine.rootObjects().value(0));
    hyperbox_app_window_chrome_apply();
}

void hyperbox_app_window_chrome_apply()
{
    if (!mainWindow)
        return;
    // The title stays the window's name for Mission Control, the Window menu and VoiceOver; only
    // the title bar stops drawing it over the app.
    NSView *view = (__bridge NSView *)reinterpret_cast<void *>(mainWindow->winId());
    view.window.titleVisibility = mainWindow->flags().testFlag(Qt::ExpandedClientAreaHint)
        ? NSWindowTitleHidden
        : NSWindowTitleVisible;
}

int hyperbox_app_title_bar_double_click()
{
    NSUserDefaults *defaults = NSUserDefaults.standardUserDefaults;
    NSString *action = [defaults stringForKey:@"AppleActionOnDoubleClick"];
    if ([action isEqualToString:@"None"])
        return 0;
    if ([action isEqualToString:@"Minimize"])
        return 2;
    // Before macOS 10.11 the setting was a switch for minimize; zoom is the default.
    if (!action && [defaults boolForKey:@"AppleMiniaturizeOnDoubleClick"])
        return 2;
    return 1;
}
