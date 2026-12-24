#include "window_chrome.h"

#include <QtCore/QPointer>
#include <QtCore/QRectF>
#include <QtGui/QWindow>
#include <QtGui/qpa/qwindowsysteminterface.h>
#include <QtQml/QQmlApplicationEngine>

#include <windows.h>
#include <commctrl.h>
#include <windowsx.h>

// The app draws the window buttons itself (WindowButtons.qml) while the window has
// Qt::ExpandedClientAreaHint. This keeps the system's part of the frame: the resize edges, and the
// maximize button as Windows knows it (its Snap Layouts flyout on hover), whose hover the QML button
// still shows. Qt's own title bar (a layered child window with its buttons) stays hidden.

namespace {

QPointer<QWindow> mainWindow;
// The QML maximize button, in the window's logical pixels.
QRectF maximizeButton;
// The pointer is on the maximize button, where Windows sends non-client messages.
bool onMaximize = false;

bool expanded()
{
    return mainWindow && mainWindow->flags().testFlag(Qt::ExpandedClientAreaHint);
}

// A screen point in the window's client area, in device pixels: what QWindowSystemInterface
// takes as a native position.
POINT clientPoint(HWND hwnd, LPARAM lParam)
{
    POINT p { GET_X_LPARAM(lParam), GET_Y_LPARAM(lParam) };
    ScreenToClient(hwnd, &p);
    return p;
}

bool onMaximizeButton(HWND hwnd, LPARAM lParam)
{
    const POINT p = clientPoint(hwnd, lParam);
    const qreal ratio = mainWindow->devicePixelRatio();
    return maximizeButton.contains(QPointF(p.x / ratio, p.y / ratio));
}

// Qt's window proc answers the hit test with its own buttons (a close on the press, no Snap
// Layouts) and sends the press to the app from inside the hit test. Hyperbox answers it whole:
// the resize edges where the window has them, the maximize button, and the client area for
// everything else (WindowChrome moves the window from the top edge).
LRESULT hitTest(HWND hwnd, LPARAM lParam)
{
    const POINT p { GET_X_LPARAM(lParam), GET_Y_LPARAM(lParam) };
    if (!IsZoomed(hwnd) && mainWindow->visibility() != QWindow::FullScreen) {
        RECT r;
        GetWindowRect(hwnd, &r);
        const UINT dpi = GetDpiForWindow(hwnd);
        const int border = GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi)
                + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
        const bool left = p.x < r.left + border;
        const bool right = p.x >= r.right - border;
        if (p.y < r.top + border)
            return left ? HTTOPLEFT : right ? HTTOPRIGHT : HTTOP;
        if (p.y >= r.bottom - border)
            return left ? HTBOTTOMLEFT : right ? HTBOTTOMRIGHT : HTBOTTOM;
        if (left)
            return HTLEFT;
        if (right)
            return HTRIGHT;
    }
    // Windows 11 keeps a press on its maximize button for itself (no button message follows),
    // so the button is the system's only while no button is held: the hover shows its tooltip and
    // the Snap Layouts flyout, and the press and release reach the QML button as a click. Qt's own
    // hit test reads the buttons the same way.
    const int primary = GetSystemMetrics(SM_SWAPBUTTON) ? VK_RBUTTON : VK_LBUTTON;
    if (GetAsyncKeyState(primary) & 0x8000)
        return HTCLIENT;
    return onMaximizeButton(hwnd, lParam) ? HTMAXBUTTON : HTCLIENT;
}

// The pointer moved on the maximize button, where Windows sends non-client messages: the QML
// button gets it as a client move, for its hover.
void sendMove(HWND hwnd, LPARAM lParam)
{
    const POINT p = clientPoint(hwnd, lParam);
    QWindowSystemInterface::handleMouseEvent<QWindowSystemInterface::SynchronousDelivery>(
            mainWindow, QPointF(p.x, p.y), QPointF(GET_X_LPARAM(lParam), GET_Y_LPARAM(lParam)),
            Qt::NoButton, Qt::NoButton, QEvent::MouseMove);
}

LRESULT CALLBACK frameProc(HWND hwnd, UINT message, WPARAM wParam, LPARAM lParam, UINT_PTR,
                           DWORD_PTR)
{
    if (!expanded())
        return DefSubclassProc(hwnd, message, wParam, lParam);
    switch (message) {
    case WM_NCHITTEST:
        return hitTest(hwnd, lParam);
    case WM_NCMOUSEMOVE:
        if (wParam != HTMAXBUTTON)
            break;
        if (!onMaximize) {
            onMaximize = true;
            TRACKMOUSEEVENT track { sizeof(track), TME_LEAVE | TME_NONCLIENT, hwnd, 0 };
            TrackMouseEvent(&track);
        }
        sendMove(hwnd, lParam);
        return 0;
    case WM_NCMOUSELEAVE:
        // Into the client area, Qt's own move follows; out of the window, the button leaves.
        if (onMaximize) {
            onMaximize = false;
            QWindowSystemInterface::handleLeaveEvent<QWindowSystemInterface::SynchronousDelivery>(
                    mainWindow);
        }
        break;
    default:
        break;
    }
    return DefSubclassProc(hwnd, message, wParam, lParam);
}

} // namespace

void hyperbox_app_window_chrome_follow(QQmlApplicationEngine &engine)
{
    mainWindow = qobject_cast<QWindow *>(engine.rootObjects().value(0));
    if (!mainWindow)
        return;
    SetWindowSubclass(reinterpret_cast<HWND>(mainWindow->winId()), frameProc, 1, 0);
    hyperbox_app_window_chrome_apply();
}

void hyperbox_app_window_chrome_apply()
{
    if (!mainWindow)
        return;
    // Qt makes its title bar window with the class name "_q_titlebar" and shows it each time
    // the flag is set; it then draws the window's title and buttons over the app. Without the
    // flag, Qt hides it itself.
    const HWND hwnd = reinterpret_cast<HWND>(mainWindow->winId());
    if (const HWND titleBar = FindWindowExW(hwnd, nullptr, L"_q_titlebar", nullptr); titleBar && expanded())
        ShowWindow(titleBar, SW_HIDE);
    onMaximize = false;
}

void hyperbox_app_window_chrome_maximize_button(double x, double y, double width, double height)
{
    maximizeButton = QRectF(x, y, width, height);
}

void hyperbox_app_window_chrome_menu(double x, double y)
{
    if (!mainWindow)
        return;
    const HWND hwnd = reinterpret_cast<HWND>(mainWindow->winId());
    const HMENU menu = GetSystemMenu(hwnd, FALSE);
    if (!menu)
        return;
    // The system sets these itself only for its own title bar.
    const bool zoomed = IsZoomed(hwnd);
    const auto state = [](bool on) { return MF_BYCOMMAND | (on ? MF_ENABLED : MF_GRAYED); };
    EnableMenuItem(menu, SC_RESTORE, state(zoomed));
    EnableMenuItem(menu, SC_MOVE, state(!zoomed));
    EnableMenuItem(menu, SC_SIZE, state(!zoomed));
    EnableMenuItem(menu, SC_MINIMIZE, state(true));
    EnableMenuItem(menu, SC_MAXIMIZE, state(!zoomed));
    EnableMenuItem(menu, SC_CLOSE, state(true));
    SetMenuDefaultItem(menu, SC_CLOSE, FALSE);
    const qreal ratio = mainWindow->devicePixelRatio();
    POINT p { LONG(x * ratio), LONG(y * ratio) };
    ClientToScreen(hwnd, &p);
    const UINT align = GetSystemMetrics(SM_MENUDROPALIGNMENT) ? TPM_RIGHTALIGN : TPM_LEFTALIGN;
    const UINT command = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | align, p.x, p.y, 0, hwnd, nullptr);
    if (command)
        PostMessageW(hwnd, WM_SYSCOMMAND, command, 0);
}
