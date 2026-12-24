#pragma once

#include <QtQuick/QQuickItem>
#include <QtQml/qqmlregistration.h>

// Rounds the corners of a window whose frame the app draws: it erases what the scene drew outside
// them, down to the window's alpha channel. Fills the window, above everything in it.
class WindowCorners : public QQuickItem {
    Q_OBJECT
    QML_ELEMENT
    Q_PROPERTY(qreal radius MEMBER m_radius NOTIFY radiusChanged)

public:
    explicit WindowCorners(QQuickItem *parent = nullptr);

signals:
    void radiusChanged();

protected:
    QSGNode *updatePaintNode(QSGNode *oldNode, UpdatePaintNodeData *) override;
    void geometryChange(const QRectF &now, const QRectF &old) override;

private:
    qreal m_radius = 0;
};
