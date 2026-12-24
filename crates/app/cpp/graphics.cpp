#include "graphics.h"

#include <QtCore/QCoreApplication>
#include <QtQml/QQmlApplicationEngine>
#include <QtQuick/QQuickWindow>

void hyperbox_app_exit_on_failed_graphics(QQmlApplicationEngine &engine, int exit_code)
{
    const auto roots = engine.rootObjects();
    for (QObject *root : roots) {
        auto *window = qobject_cast<QQuickWindow *>(root);
        if (!window)
            continue;
        // Qt aborts only when nothing is connected to this signal.
        QObject::connect(window, &QQuickWindow::sceneGraphError, window,
                         [exit_code](QQuickWindow::SceneGraphError, const QString &message) {
                             qCritical().noquote() << message;
                             QMetaObject::invokeMethod(
                                 QCoreApplication::instance(), [exit_code] { QCoreApplication::exit(exit_code); },
                                 Qt::QueuedConnection);
                         });
    }
}
