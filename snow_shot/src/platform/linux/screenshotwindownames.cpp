// SPDX-License-Identifier: GPL-3.0-only
#include "snow_shot/platform/screenshotwindownames.h"

#include <QByteArray>
#include <QString>
#include <QStringList>

#include <xcb/xcb.h>

#include <algorithm>
#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <memory>
#include <optional>
#include <span>

namespace snow_shot::platform {
namespace {
// One throwaway connection per query keeps the GUI thread free of shared X11
// state; capture-path queries are rare and never run in a loop.
class Connection {
  public:
    Connection() : m_connection(xcb_connect(nullptr, nullptr)) {
        if (m_connection != nullptr && xcb_connection_has_error(m_connection))
            reset();
    }
    ~Connection() {
        reset();
    }
    Connection(const Connection&) = delete;
    Connection& operator=(const Connection&) = delete;

    [[nodiscard]] xcb_connection_t* get() const {
        return m_connection;
    }
    [[nodiscard]] xcb_screen_t* screen() const {
        if (m_connection == nullptr)
            return nullptr;
        xcb_screen_iterator_t screens = xcb_setup_roots_iterator(xcb_get_setup(m_connection));
        return screens.rem > 0 ? screens.data : nullptr;
    }

  private:
    void reset() {
        if (m_connection != nullptr) {
            xcb_disconnect(m_connection);
            m_connection = nullptr;
        }
    }
    xcb_connection_t* m_connection = nullptr;
};

struct Atom {
    xcb_atom_t value = XCB_ATOM_NONE;
};

Atom intern(xcb_connection_t* connection, const char* name) {
    const xcb_intern_atom_reply_t* reply = xcb_intern_atom_reply(
        connection, xcb_intern_atom(connection, 0, static_cast<std::uint16_t>(std::strlen(name)),
                                    name),
        nullptr);
    Atom atom;
    if (reply != nullptr) {
        atom.value = reply->atom;
        std::free(const_cast<xcb_intern_atom_reply_t*>(reply));
    }
    return atom;
}

// Reads a STRING or UTF8_STRING property. Long titles are truncated by the
// server, which is acceptable for a filename component.
std::optional<QByteArray> readStringProperty(xcb_connection_t* connection, xcb_window_t window,
                                             xcb_atom_t property) {
    if (property == XCB_ATOM_NONE)
        return std::nullopt;
    const xcb_get_property_reply_t* reply = xcb_get_property_reply(
        connection,
        xcb_get_property(connection, 0, window, property, XCB_ATOM_ANY, 0, 1024), nullptr);
    if (reply == nullptr)
        return std::nullopt;
    std::optional<QByteArray> result;
    const int length = xcb_get_property_value_length(reply);
    if (length > 0) {
        result = QByteArray(static_cast<const char*>(xcb_get_property_value(reply)), length);
    }
    std::free(const_cast<xcb_get_property_reply_t*>(reply));
    return result;
}

// WM_CLASS carries "instance\0class\0"; the second token is the user-facing
// application name, matching what taskbars display.
QString applicationNameFor(xcb_connection_t* connection, xcb_window_t window) {
    const Atom atom = intern(connection, "WM_CLASS");
    const std::optional<QByteArray> raw = readStringProperty(connection, window, atom.value);
    if (!raw || raw->isEmpty())
        return {};
    QStringList parts = QString::fromLocal8Bit(*raw).split(QChar(u'\0'), Qt::SkipEmptyParts);
    if (parts.isEmpty())
        return {};
    // The trailing empty token after the final NUL is dropped by SkipEmptyParts.
    return parts.size() >= 2 ? parts.at(1) : parts.constFirst();
}

QString windowNameFor(xcb_connection_t* connection, xcb_window_t window) {
    const Atom utf8 = intern(connection, "_NET_WM_NAME");
    const Atom legacy = intern(connection, "WM_NAME");
    const std::optional<QByteArray> raw = readStringProperty(connection, window, utf8.value);
    if (raw && !raw->isEmpty())
        return QString::fromUtf8(*raw);
    const std::optional<QByteArray> fallback = readStringProperty(connection, window, legacy.value);
    if (fallback && !fallback->isEmpty())
        return QString::fromLocal8Bit(*fallback);
    return {};
}

// Returns the deepest child of the root that contains the point, which is the
// top-level client window the compositor draws there. Reparenting window
// managers insert intermediate frames, so descend rather than stopping early.
xcb_window_t windowAtPoint(xcb_connection_t* connection, xcb_window_t root, int x, int y,
                           std::span<const std::uintptr_t> excluded) {
    xcb_window_t current = root;
    for (;;) {
        const xcb_query_tree_reply_t* tree =
            xcb_query_tree_reply(connection, xcb_query_tree(connection, current), nullptr);
        if (tree == nullptr)
            return XCB_WINDOW_NONE;
        xcb_window_t found = XCB_WINDOW_NONE;
        xcb_window_t* children = xcb_query_tree_children(tree);
        const int count = xcb_query_tree_children_length(tree);
        // Later siblings are stacked above earlier ones, so scan in reverse.
        for (int i = count - 1; i >= 0; --i) {
            const xcb_window_t child = children[i];
            if (std::find(excluded.begin(), excluded.end(),
                          static_cast<std::uintptr_t>(child)) != excluded.end()) {
                continue;
            }
            const xcb_get_geometry_reply_t* geometry = xcb_get_geometry_reply(
                connection, xcb_get_geometry(connection, child), nullptr);
            if (geometry == nullptr)
                continue;
            const bool inside = x >= geometry->x && x < geometry->x + geometry->width &&
                                y >= geometry->y && y < geometry->y + geometry->height;
            std::free(const_cast<xcb_get_geometry_reply_t*>(geometry));
            if (inside) {
                found = child;
                break;
            }
        }
        std::free(tree);
        if (found == XCB_WINDOW_NONE)
            return current == root ? XCB_WINDOW_NONE : current;
        current = found;
    }
}
} // namespace

storage::ScreenshotExportContext screenshotWindowNamesForWindow(
    std::uintptr_t windowId, storage::ScreenshotWindowNameFields fields) {
    storage::ScreenshotExportContext context;
    if (windowId == 0 || !fields.any())
        return context;
    const Connection connection;
    if (connection.get() == nullptr)
        return context;
    const auto window = static_cast<xcb_window_t>(windowId);
    if (fields.applicationName)
        context.applicationName = applicationNameFor(connection.get(), window);
    if (fields.windowName)
        context.windowName = windowNameFor(connection.get(), window);
    return context;
}

storage::ScreenshotExportContext screenshotWindowNamesAtPoint(
    const QPointF& point, std::span<const std::uintptr_t> excludedWindows,
    storage::ScreenshotWindowNameFields fields) {
    storage::ScreenshotExportContext context;
    if (!fields.any())
        return context;
    const Connection connection;
    if (connection.get() == nullptr || connection.screen() == nullptr)
        return context;
    const xcb_window_t window = windowAtPoint(connection.get(), connection.screen()->root,
                                              static_cast<int>(point.x()),
                                              static_cast<int>(point.y()), excludedWindows);
    if (window == XCB_WINDOW_NONE)
        return context;
    return screenshotWindowNamesForWindow(static_cast<std::uintptr_t>(window), fields);
}
} // namespace snow_shot::platform
