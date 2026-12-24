#include "graphics.h"

#include <QtQuick/QQuickWindow>

bool Graphics::shaders() const
{
    return QQuickWindow::sceneGraphBackend() != QLatin1String("software");
}
