#include "instance.h"
#include <QtCore/QPointer>
#include <QtCore/QSocketNotifier>
#include <QtGui/QGuiApplication>
#include <QtGui/QWindow>
#include <QtQml/QQmlApplicationEngine>
#if QT_CONFIG(xcb)
#include <QtGui/private/qtx11extras_p.h>
#endif
#ifdef HYPERBOX_QT_WAYLAND
#include <QtWaylandClient/private/qwaylandwindow_p.h>
#endif
#ifdef Q_OS_MACOS
#include <QtGui/QFileOpenEvent>
#endif
#ifndef Q_OS_WIN
#include <sys/socket.h>
#endif

// Both entry points run on the GUI thread. QPointer clears when the engine releases its window.
static QPointer<QWindow> mailWindow;

#ifdef Q_OS_MACOS
// instance.rs: a link the system opened with this app.
extern "C" void hyperbox_app_open_link(const char *link);

// Launch Services talks to the running app: a `mailto:` link (the bundle's URL type) comes as a
// file-open event, and a click on the Dock icon activates the app. The window comes back when
// the app is activated with no visible window (the person closed it; the app ran on).
class LaunchServices : public QObject
{
public:
    using QObject::QObject;

protected:
    bool eventFilter(QObject *, QEvent *event) override
    {
        if (event->type() == QEvent::FileOpen) {
            const auto url = static_cast<QFileOpenEvent *>(event)->url();
            hyperbox_app_open_link(url.toString(QUrl::FullyEncoded).toUtf8().constData());
            return true;
        }
        if (event->type() == QEvent::ApplicationActivate && mailWindow && !mailWindow->isVisible())
            hyperbox_app_activate_window({});
        return false;
    }
};
#endif

void hyperbox_app_activate_window(const QString &token)
{
    // The token matters on Wayland and X11 only.
    Q_UNUSED(token);
    if (!mailWindow)
        return;
    auto *window = mailWindow.data();
    // A window that started hidden (--background) restores its saved size first (Main.qml).
    QMetaObject::invokeMethod(window, "openWindow");
    window->setWindowStates(window->windowStates() & ~Qt::WindowMinimized);
    window->setVisible(true);
#ifdef HYPERBOX_QT_WAYLAND
    if (auto *wayland = dynamic_cast<QtWaylandClient::QWaylandWindow *>(window->handle())) {
        if (!token.isEmpty())
            wayland->setXdgActivationToken(token);
    }
#endif
#if QT_CONFIG(xcb)
    if (QX11Info::isPlatformX11()) {
        // The previous click in this process may predate a focus change in another app.
        // Use the server time of this launch for the window manager's activation request.
        QX11Info::setAppTime(QX11Info::getTimestamp());
        window->raise();
    }
#endif
    window->requestActivate();
}

void hyperbox_app_watch_launcher(QQmlApplicationEngine &engine, int socket)
{
    auto *window = qobject_cast<QWindow *>(engine.rootObjects().value(0));
    if (!window)
        return;
    mailWindow = window;
#ifdef Q_OS_MACOS
    qApp->installEventFilter(new LaunchServices(qApp));
#endif
#ifdef Q_OS_WIN
    // Windows has no launcher socket: instance.rs reads the launcher pipe on a thread and calls
    // hyperbox_app_launch.
    Q_UNUSED(socket);
#else
    auto *notifier = new QSocketNotifier(socket, QSocketNotifier::Read, window);
    QObject::connect(notifier, &QSocketNotifier::activated, window, [socket] {
        // "compose\n" (the desktop entry's Compose action) or "mailto\n" and a JSON line (a
        // mailto: link, instance.rs), then the activation token.
        QByteArray payload(64 * 1024, Qt::Uninitialized);
        const auto size = recv(socket, payload.data(), payload.size(), MSG_DONTWAIT);
        if (size < 0)
            return;
        payload.truncate(size);
        const auto compose = payload.startsWith("compose\n");
        QString mailto;
        if (compose) {
            payload.remove(0, 8);
        } else if (payload.startsWith("mailto\n")) {
            const auto end = payload.indexOf('\n', 7);
            if (end < 0)
                return;
            mailto = QString::fromUtf8(payload.mid(7, end - 7));
            payload.remove(0, end + 1);
        }
        hyperbox_app_launch(QString::fromUtf8(payload), compose, mailto);
    });
#endif
}

// Raises the window for a Windows toast activation, from its COM thread.
void hyperbox_app_notification_activated()
{
    if (!qApp)
        return;
    QMetaObject::invokeMethod(qApp, [] { hyperbox_app_activate_window({}); }, Qt::QueuedConnection);
}

// From any thread (D-Bus activation, docs/adr/0009): shows the window on the GUI thread and,
// for the Compose action, starts a new message; for a mailto: link (`mailto`: its fields as
// JSON), a new message from it (Main.qml).
void hyperbox_app_launch(const QString &token, bool compose, const QString &mailto)
{
    QMetaObject::invokeMethod(qApp, [token, compose, mailto] {
        hyperbox_app_activate_window(token);
        if (!mailWindow)
            return;
        if (!mailto.isEmpty())
            QMetaObject::invokeMethod(mailWindow.data(), "composeFromMailto", Q_ARG(QString, mailto));
        else if (compose)
            QMetaObject::invokeMethod(mailWindow.data(), "composeFromLaunch");
    }, Qt::QueuedConnection);
}
