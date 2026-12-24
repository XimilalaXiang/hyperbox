#pragma once

#include <QtCore/QObject>
#include <QtQml/qqmlregistration.h>

// What the scene graph can draw. Without a working GPU, Hyperbox draws with the processor (Qt's
// software backend), which shows nothing for a ShaderEffect and for a layer that has one as its
// effect. A part whose content goes through a shader draws it without the shader then:
//     layer.enabled: Graphics.shaders
class Graphics : public QObject {
    Q_OBJECT
    QML_ELEMENT
    QML_SINGLETON
    Q_PROPERTY(bool shaders READ shaders CONSTANT)

public:
    bool shaders() const;
};
