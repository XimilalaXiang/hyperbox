#include "window_chrome.h"

#include <QtCore/QPointer>
#include <QtGui/QGuiApplication>
#include <QtQml/QQmlApplicationEngine>
#include <QtQuick/QQuickWindow>

#ifdef HYPERBOX_QT_WAYLAND
#include <QtGui/QImage>
#include <QtWaylandClient/private/qwayland-viewporter.h>
#include <QtWaylandClient/private/qwayland-wayland.h>
#include <QtWaylandClient/private/qwaylanddisplay_p.h>
#include <QtWaylandClient/private/qwaylandsurface_p.h>
#include <QtWaylandClient/private/qwaylandshellsurface_p.h>
#include <QtWaylandClient/private/qwaylandshmbackingstore_p.h>
#include <QtWaylandClient/private/qwaylandwindow_p.h>

#include <algorithm>
#include <array>
#include <cmath>
#include <memory>
#include <vector>
#endif

// The app draws the whole frame while the window has Qt::FramelessWindowHint (WindowEdge.qml,
// WindowButtons.qml): the desktop then gives it no title bar, and on Wayland no shadow either.
// There Hyperbox draws the shadow in subsurfaces around the window, below it.

static bool onWayland()
{
    return QGuiApplication::platformName().startsWith(QLatin1String("wayland"));
}

bool hyperbox_app_window_on_desktop()
{
    return onWayland() || QGuiApplication::platformName() == QLatin1String("xcb");
}

#ifdef HYPERBOX_QT_WAYLAND

using namespace QtWaylandClient;

namespace {

// The window's corner radius (Theme.radiusLg), in logical pixels. WindowEdge.qml rounds the
// window by the same number (Main's `cornerRadius`).
constexpr int Radius = 12;
// How far the shadow reaches outside the window.
constexpr int Reach = 48;
// How far a corner piece reaches into the window: past it, the shadow is the same all along an edge.
constexpr int Inside = 60;
constexpr int Corner = Reach + Inside;
// One stretched pixel between the corners.
constexpr int ImageSide = 2 * Corner + 1;

struct Layer {
    double sigma;
    int down;
    double opacity;
};
// A close contact shadow and a wide soft one, as desktops draw a window's; a window in the
// background keeps a lighter one.
constexpr std::array<Layer, 2> Active { { { 4, 1, 0.22 }, { 15, 6, 0.34 } } };
constexpr std::array<Layer, 2> Inactive { { { 4, 1, 0.16 }, { 12, 3, 0.18 } } };

// A rounded square's shadow: its coverage, blurred along x and then y.
std::vector<double> blurredSquare(double sigma)
{
    const auto at = [](int x, int y) { return size_t(y) * ImageSide + size_t(x); };
    std::vector<double> mask(size_t(ImageSide) * ImageSide, 0.0);
    const double low = Reach + Radius;
    const double high = ImageSide - low;
    for (int y = Reach; y < ImageSide - Reach; ++y) {
        for (int x = Reach; x < ImageSide - Reach; ++x) {
            const double cx = std::clamp(x + 0.5, low, high) - (x + 0.5);
            const double cy = std::clamp(y + 0.5, low, high) - (y + 0.5);
            mask[at(x, y)] = std::clamp(Radius + 0.5 - std::hypot(cx, cy), 0.0, 1.0);
        }
    }
    const int extent = int(std::ceil(3 * sigma));
    std::vector<double> kernel(size_t(2 * extent + 1));
    double sum = 0;
    for (int i = -extent; i <= extent; ++i)
        sum += kernel[size_t(i + extent)] = std::exp(-i * i / (2 * sigma * sigma));
    const auto blur = [&](const std::vector<double> &from, int dx, int dy) {
        std::vector<double> to(from.size(), 0.0);
        for (int y = 0; y < ImageSide; ++y) {
            for (int x = 0; x < ImageSide; ++x) {
                double value = 0;
                for (int i = -extent; i <= extent; ++i) {
                    const int px = x + i * dx, py = y + i * dy;
                    if (px >= 0 && py >= 0 && px < ImageSide && py < ImageSide)
                        value += from[at(px, py)] * kernel[size_t(i + extent)];
                }
                to[at(x, y)] = value / sum;
            }
        }
        return to;
    };
    return blur(blur(mask, 1, 0), 0, 1);
}

QImage paintShadow(const std::array<Layer, 2> &layers)
{
    QImage image(ImageSide, ImageSide, QImage::Format_ARGB32_Premultiplied);
    image.fill(Qt::transparent);
    for (const Layer &layer : layers) {
        const std::vector<double> shape = blurredSquare(layer.sigma);
        for (int y = layer.down; y < ImageSide; ++y) {
            auto *line = reinterpret_cast<QRgb *>(image.scanLine(y));
            for (int x = 0; x < ImageSide; ++x) {
                // Fades to nothing at the image's edge, where the wide layer is not quite 0.
                const int edge = std::min({ x, y, ImageSide - 1 - x, ImageSide - 1 - y });
                const double alpha = shape[size_t(y - layer.down) * ImageSide + size_t(x)] * layer.opacity
                        * std::min(1.0, edge / 8.0);
                const double under = qAlpha(line[x]) / 255.0;
                line[x] = qRgba(0, 0, 0, int(std::lround((alpha + under * (1 - alpha)) * 255)));
            }
        }
    }
    return image;
}

// The shadow around one native window: one image cut in nine without its middle. The corners keep
// their size and the edges stretch (wp_viewporter), so a resize sends no pixels. Each piece has its
// own buffer: Mutter fades the ends of a stretched part of a larger one. Each piece takes no input:
// the pointer beside the window belongs to what is under it. The pieces change together with the
// window's next frame (a subsurface's synchronized mode).
class Shadow
{
public:
    static std::unique_ptr<Shadow> create(QWaylandWindow *window)
    {
        QWaylandDisplay *display = window->display();
        if (!window->wlSurface() || !display->viewporter())
            return nullptr;
        for (const auto &global : display->globals()) {
            if (global.interface == QLatin1String("wl_subcompositor"))
                return std::unique_ptr<Shadow>(new Shadow(window, global.id));
        }
        return nullptr;
    }

    ~Shadow()
    {
        for (Piece &piece : m_pieces) {
            piece.viewport.destroy();
            piece.role.destroy();
            piece.surface.destroy();
        }
        m_subcompositor.destroy();
    }

    // Shows the shadow around a window of this size.
    void place(const QSize &window, bool active)
    {
        const Buffers &buffers = painted(active);
        const bool changed = &buffers != m_shown;
        m_shown = &buffers;
        const std::array<int, 3> wide { Corner, std::max(1, window.width() - 2 * Inside), Corner };
        const std::array<int, 3> high { Corner, std::max(1, window.height() - 2 * Inside), Corner };
        const std::array<int, 3> left { -Reach, Inside, window.width() - Inside };
        const std::array<int, 3> top { -Reach, Inside, window.height() - Inside };
        size_t next = 0;
        for (size_t row = 0; row < 3; ++row) {
            for (size_t column = 0; column < 3; ++column) {
                if (row == 1 && column == 1)
                    continue;
                const size_t index = next++;
                Piece &piece = m_pieces[index];
                piece.role.set_position(left[column], top[row]);
                piece.viewport.set_destination(wide[column], high[row]);
                if (changed) {
                    piece.surface.attach(buffers[index]->buffer(), 0, 0);
                    piece.surface.damage(0, 0, INT32_MAX, INT32_MAX);
                }
                piece.surface.commit();
            }
        }
    }

    // Without a buffer a surface does not show. Destroying the pieces while they show does not do
    // it: Mutter kept the last one on the screen.
    void hide()
    {
        if (!m_shown)
            return;
        m_shown = nullptr;
        for (Piece &piece : m_pieces) {
            piece.surface.attach(nullptr, 0, 0);
            piece.surface.commit();
        }
    }

private:
    struct Piece {
        QtWayland::wl_surface surface;
        QtWayland::wl_subsurface role;
        QtWayland::wp_viewport viewport;
    };
    using Buffers = std::array<std::unique_ptr<QWaylandShmBuffer>, 8>;

    Shadow(QWaylandWindow *window, uint32_t subcompositor)
        : m_display(window->display())
        , m_subcompositor(window->display()->wl_registry(), subcompositor, 1)
    {
        QtWayland::wl_region none(m_display->compositor()->create_region());
        for (Piece &piece : m_pieces) {
            piece.surface.init(m_display->compositor()->create_surface());
            piece.surface.set_input_region(none.object());
            piece.role.init(m_subcompositor.get_subsurface(piece.surface.object(), window->wlSurface()));
            piece.role.place_below(window->wlSurface());
            piece.viewport.init(m_display->viewporter()->get_viewport(piece.surface.object()));
        }
        none.destroy();
    }

    const Buffers &painted(bool active)
    {
        Buffers &made = active ? m_active : m_inactive;
        if (made.front())
            return made;
        const QImage image = paintShadow(active ? Active : Inactive);
        const std::array<int, 3> from { 0, Corner, Corner + 1 };
        const std::array<int, 3> part { Corner, 1, Corner };
        size_t next = 0;
        for (size_t row = 0; row < 3; ++row) {
            for (size_t column = 0; column < 3; ++column) {
                if (row == 1 && column == 1)
                    continue;
                auto &piece = made[next++];
                const QSize size(part[column], part[row]);
                piece = std::make_unique<QWaylandShmBuffer>(m_display, size, image.format());
                for (int y = 0; y < size.height(); ++y) {
                    const auto *line = reinterpret_cast<const QRgb *>(image.constScanLine(from[row] + y));
                    std::copy_n(line + from[column], size.width(),
                                reinterpret_cast<QRgb *>(piece->image()->scanLine(y)));
                }
            }
        }
        return made;
    }

    QWaylandDisplay *m_display;
    QtWayland::wl_subcompositor m_subcompositor;
    std::array<Piece, 8> m_pieces;
    Buffers m_active, m_inactive;
    const Buffers *m_shown = nullptr;
};

QPointer<QQuickWindow> mainWindow;
QPointer<QWaylandWindow> native;
std::unique_ptr<Shadow> shadow;

void update()
{
    if (!mainWindow || !native || !native->wlSurface())
        return;
    const bool drawn = mainWindow->flags().testFlag(Qt::FramelessWindowHint);
    const bool tiled = native->toplevelWindowTilingStates() != QWaylandWindow::WindowNoState;
    const bool floats = drawn && !tiled
            && !(native->windowStates() & (Qt::WindowMaximized | Qt::WindowFullScreen));
    mainWindow->setProperty("cornerRadius", floats ? Radius : 0);
    const QSize size = native->geometry().size();

    // The window has an alpha channel for its corners only: the compositor still draws the rest
    // without blending, and nothing under it. Where Qt draws the title bar, the window's part of
    // the surface starts inside Qt's margins.
    QRegion opaque(QRect(QPoint(0, 0), size));
    if (floats) {
        for (const QPoint &corner : { QPoint(0, 0), QPoint(size.width() - Radius, 0),
                                      QPoint(0, size.height() - Radius),
                                      QPoint(size.width() - Radius, size.height() - Radius) })
            opaque -= QRect(corner, QSize(Radius, Radius));
    }
    const QMargins margins = native->clientSideMargins();
    QtWayland::wl_region region(native->display()->createRegion(opaque.translated(margins.left(), margins.top())));
    native->waylandSurface()->set_opaque_region(region.object());
    region.destroy();

    if (floats && !shadow)
        shadow = Shadow::create(native);
    if (shadow && floats)
        shadow->place(size, mainWindow->isActive());
    else if (shadow)
        shadow->hide();
    // The changes wait for the window's next frame.
    mainWindow->update();
}

// The native window exists from the first show; its surface goes with each hide.
void followNative()
{
    auto *now = dynamic_cast<QWaylandWindow *>(mainWindow->handle());
    if (now != native) {
        shadow.reset();
        native = now;
        if (native) {
            QObject::connect(native, &QWaylandWindow::wlSurfaceCreated, mainWindow, &update);
            QObject::connect(native, &QWaylandWindow::wlSurfaceDestroyed, mainWindow, [] { shadow.reset(); });
        }
    }
    update();
}

} // namespace

void hyperbox_app_window_chrome_follow(QQmlApplicationEngine &engine)
{
    mainWindow = qobject_cast<QQuickWindow *>(engine.rootObjects().value(0));
    if (!mainWindow || !onWayland())
        return;
    QSurfaceFormat format = mainWindow->requestedFormat();
    format.setAlphaBufferSize(8);
    mainWindow->setFormat(format);
    // Queued: Qt says it before it makes the native window.
    QObject::connect(mainWindow, &QWindow::visibleChanged, mainWindow, &followNative, Qt::QueuedConnection);
    QObject::connect(mainWindow, &QWindow::widthChanged, mainWindow, &update);
    QObject::connect(mainWindow, &QWindow::heightChanged, mainWindow, &update);
    QObject::connect(mainWindow, &QWindow::windowStateChanged, mainWindow, &update);
    QObject::connect(mainWindow, &QWindow::activeChanged, mainWindow, &update);
    followNative();
}

void hyperbox_app_window_chrome_apply()
{
    update();
}

void hyperbox_app_window_chrome_menu(double, double)
{
    if (native && native->shellSurface() && native->display()->defaultInputDevice())
        native->shellSurface()->showWindowMenu(native->display()->defaultInputDevice());
}

#else

void hyperbox_app_window_chrome_follow(QQmlApplicationEngine &) {}
void hyperbox_app_window_chrome_apply() {}
void hyperbox_app_window_chrome_menu(double, double) {}

#endif
