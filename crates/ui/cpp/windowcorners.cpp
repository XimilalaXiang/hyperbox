#include "windowcorners.h"

#include <QtQuick/QSGGeometryNode>
#include <QtQuick/QSGMaterial>

namespace {

class EraseShader : public QSGMaterialShader {
public:
    EraseShader() {
        const QString folder = QStringLiteral(":/qt/qml/Hyperbox/Ui/qml/foundation/shaders/");
        setShaderFileName(VertexStage, folder + QStringLiteral("windowcorners.vert.qsb"));
        setShaderFileName(FragmentStage, folder + QStringLiteral("windowcorners.frag.qsb"));
        setFlag(UpdatesGraphicsPipelineState);
    }

    bool updateUniformData(RenderState &state, QSGMaterial *, QSGMaterial *) override {
        if (!state.isMatrixDirty())
            return false;
        const QMatrix4x4 matrix = state.combinedMatrix();
        memcpy(state.uniformData()->data(), matrix.constData(), 64);
        return true;
    }

    // The shader's alpha is how much of the window goes: color and alpha both lose it.
    bool updateGraphicsPipelineState(RenderState &, GraphicsPipelineState *pipeline, QSGMaterial *,
                                     QSGMaterial *) override {
        pipeline->blendEnable = true;
        pipeline->separateBlendFactors = false;
        pipeline->srcColor = GraphicsPipelineState::Zero;
        pipeline->dstColor = GraphicsPipelineState::OneMinusSrcAlpha;
        return true;
    }
};

class EraseMaterial : public QSGMaterial {
public:
    EraseMaterial() { setFlag(Blending); }
    QSGMaterialType *type() const override {
        static QSGMaterialType type;
        return &type;
    }
    QSGMaterialShader *createShader(QSGRendererInterface::RenderMode) const override {
        return new EraseShader;
    }
    int compare(const QSGMaterial *) const override { return 0; }
};

} // namespace

WindowCorners::WindowCorners(QQuickItem *parent) : QQuickItem(parent) {
    setFlag(ItemHasContents);
    connect(this, &WindowCorners::radiusChanged, this, &QQuickItem::update);
}

void WindowCorners::geometryChange(const QRectF &now, const QRectF &old) {
    QQuickItem::geometryChange(now, old);
    if (now.size() != old.size())
        update();
}

// One square per corner. A vertex carries its distance from the corner's circle in radii, so the
// shader finds the edge of the circle at any display scale.
QSGNode *WindowCorners::updatePaintNode(QSGNode *oldNode, UpdatePaintNodeData *) {
    if (m_radius <= 0 || width() < 2 * m_radius || height() < 2 * m_radius) {
        delete oldNode;
        return nullptr;
    }
    auto *node = static_cast<QSGGeometryNode *>(oldNode);
    if (!node) {
        node = new QSGGeometryNode;
        auto *geometry = new QSGGeometry(QSGGeometry::defaultAttributes_TexturedPoint2D(), 4 * 6);
        geometry->setDrawingMode(QSGGeometry::DrawTriangles);
        node->setGeometry(geometry);
        node->setFlag(QSGNode::OwnsGeometry);
        node->setMaterial(new EraseMaterial);
        node->setFlag(QSGNode::OwnsMaterial);
    }
    auto *v = node->geometry()->vertexDataAsTexturedPoint2D();
    const float r = float(m_radius), w = float(width()), h = float(height());
    const auto corner = [&](float x, float y, float cx, float cy) {
        // (cx, cy): the circle's middle, from the square's origin, in radii.
        const auto point = [&](float px, float py) {
            (v++)->set(x + px * r, y + py * r, px - cx, py - cy);
        };
        point(0, 0); point(1, 0); point(0, 1);
        point(1, 0); point(1, 1); point(0, 1);
    };
    corner(0, 0, 1, 1);
    corner(w - r, 0, 0, 1);
    corner(0, h - r, 1, 0);
    corner(w - r, h - r, 0, 0);
    node->markDirty(QSGNode::DirtyGeometry);
    return node;
}
