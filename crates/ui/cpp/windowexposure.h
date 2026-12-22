#pragma once

#include <QtCore/QObject>
#include <QtCore/QPointer>
#include <QtQml/qqml.h>
#include <QtQml/qqmlregistration.h>

class QQuickItem;
class QQuickWindow;

// Whether the window of an item can be seen: false while it is hidden (the app in the tray),
// minimized or, where the desktop tells it, covered. An item's `visible` stays true in such a
// window, and an endless animation there wakes the GUI thread at the display's refresh rate, with
// nothing to draw. So each endless loop binds to it:
//     NumberAnimation { loops: Animation.Infinite; running: root.visible && root.WindowExposure.exposed }
class WindowExposure : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_UNCREATABLE("WindowExposure is an attached property of an item")
    QML_ATTACHED(WindowExposure)
    Q_PROPERTY(bool exposed READ exposed NOTIFY exposedChanged)

public:
    explicit WindowExposure(QObject *parent);

    static WindowExposure *qmlAttachedProperties(QObject *object) { return new WindowExposure(object); }

    bool exposed() const { return m_exposed; }
    bool eventFilter(QObject *watched, QEvent *event) override;

signals:
    void exposedChanged();

private:
    void follow(QQuickWindow *window);
    void update();

    QPointer<QQuickWindow> m_window;
    bool m_exposed = false;
};
