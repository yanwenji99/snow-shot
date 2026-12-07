#include "snow_shot/platform/windowcaptureexclusion.h"

#include <QWidget>

namespace snow_shot::platform {
// X11 has no compositor-level capture exclusion: there is no per-window flag
// that hides a window from other clients' screen grabs the way
// SetWindowDisplayAffinity and NSWindowSharingNone do. Linux builds therefore
// report "cannot exclude" so callers keep their generic overlay-drawing path.
// Screen capture still works; only the capture-toolbar self-exclusion hint is
// unavailable.
bool setWindowExcludedFromCapture(QWidget* window, bool excluded) {
    Q_UNUSED(window)
    Q_UNUSED(excluded)
    return false;
}

std::optional<std::uint32_t> captureWindowId(QWidget* window) {
    Q_UNUSED(window)
    return std::nullopt;
}
} // namespace snow_shot::platform
