#include "snow/image/codec.h"

#if defined(SNOW_IMAGE_HAS_PNG)
#include <zlib.h>

// Windows and macOS build the repository zlib-ng compatibility overlay. Linux
// distributions that only ship upstream zlib define SNOW_IMAGE_SYSTEM_ZLIB, and
// the codecs stay on the shared zlib ABI either way.
#if !defined(ZLIBNG_VERSION) && !defined(SNOW_IMAGE_SYSTEM_ZLIB)
#error "snow_image PNG support requires the repository zlib-ng compatibility overlay"
#endif
#endif

namespace snow::image {

std::string_view compression_backend_version(Format format) noexcept {
#if defined(SNOW_IMAGE_HAS_PNG)
    if (format == Format::png)
        return zlibVersion();
#else
    (void)format;
#endif
    return {};
}

} // namespace snow::image
