#include "windowexposure.h"

#include <QtCore/QEvent>
#include <QtQml/QQmlInfo>
#include <QtQuick/QQuickItem>
#include <QtQuick/QQuickWindow>

WindowExposure::WindowExposure(QObject *parent)
    : QObject(parent)
{
    auto *item = qobject_cast<QQuickItem *>(parent);
    if (!item) {
        qmlWarning(parent) << "WindowExposure attaches to an item only";
        return;
    }
    connect(item, &QQuickItem::windowChanged, this, &WindowExposure::follow);
    follow(item->window());
}

bool WindowExposure::eventFilter(QObject *watched, QEvent *event)
{
    // Qt sets the new state before it sends the event.
    if (watched == m_window && (event->type() == QEvent::Expose || event->type() == QEvent::Hide))
        update();
    return false;
}

void WindowExposure::follow(QQuickWindow *window)
{
    if (m_window)
        m_window->removeEventFilter(this);
    m_window = window;
    if (m_window)
        m_window->installEventFilter(this);
    update();
}

void WindowExposure::update()
{
    const bool exposed = m_window && m_window->isVisible() && m_window->isExposed();
    if (exposed == m_exposed)
        return;
    m_exposed = exposed;
    emit exposedChanged();
}
