#include "snow_shot/platform/selectedfiles.h"

namespace snow_shot::platform {
namespace {
// Linux has no cross-desktop protocol for reading the file manager's current
// selection: Nautilus, Dolphin, and Thunar each expose their own D-Bus surface,
// and the XDG desktop portal has no selection query. Report the feature as
// unavailable so callers fall back to their generic capture path instead of
// returning a stale or empty list that looks like a successful query.
class UnsupportedSelectedFileBackend final : public SelectedFileBackend {
  public:
    SelectedFileTarget captureTarget() const override {
        return {};
    }

    bool isValidTarget(const SelectedFileTarget&) const override {
        return false;
    }

    SelectedFileResult selectedFiles(const SelectedFileTarget&,
                                     const std::function<bool()>& cancelled) const override {
        if (cancelled())
            return {};
        return {{}, SelectedFileError::Unavailable};
    }
};
} // namespace

std::shared_ptr<SelectedFileBackend> createSelectedFileBackend() {
    return std::make_shared<UnsupportedSelectedFileBackend>();
}
} // namespace snow_shot::platform
