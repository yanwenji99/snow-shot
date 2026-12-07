# Building Snow Shot on Linux

Snow Shot targets Ubuntu 24.04 (noble) on amd64 under an X11 session. Linux Mint
22.x is compatible because it ships the same baseline. Wayland is not supported
yet: under Wayland the compositor will not hand a screen capture client the
frames these back ends expect, so run the session under X11 or XWayland with
`XDG_SESSION_TYPE=x11`.

The Linux port covers the core capture surface — screenshot, annotation, pin to
screen, and settings. Screen recording, the webcam, the standalone OCR process,
QR recognition, and self-update are Windows and macOS features and are compiled
out on Linux.

## Prerequisites

Qt comes from the distribution, not from vcpkg, so no third-party apt source is
required. The image codecs still come from the repository vcpkg overlay because
noble does not package them.

```sh
sudo apt-get install -y \
  ninja-build pkg-config git curl unzip \
  qt6-base-dev qt6-base-private-dev qt6-svg-dev \
  qt6-tools-dev qt6-l10n-tools qt6-translations-l10n \
  libx11-dev libxcb1-dev libxcb-shm0-dev libxcb-cursor-dev \
  libxkbcommon-x11-dev libxi-dev libxtst-dev libxrandr-dev \
  libgl1-mesa-dev libfontconfig1-dev libfreetype-dev
```

The project requires CMake 4.2 or newer; noble ships 3.28. Install the upstream
release into a prefix you control:

```sh
curl -L --http1.1 --retry 5 --retry-all-errors -C - \
  -o /tmp/cmake.tar.gz \
  "https://github.com/Kitware/CMake/releases/download/v4.5.1/cmake-4.5.1-linux-x86_64.tar.gz"
mkdir -p ~/.local/opt
tar -xzf /tmp/cmake.tar.gz -C ~/.local/opt
ln -sfn ~/.local/opt/cmake-4.5.1-linux-x86_64 ~/.local/opt/cmake
mkdir -p ~/.local/bin
for tool in cmake ctest cpack; do
  ln -sf ~/.local/opt/cmake/bin/$tool ~/.local/bin/$tool
done
```

Put `~/.local/bin` on `PATH` before anything else. Rust 1.97.1 with the
`x86_64-unknown-linux-gnu` target is required for the capture libraries.

## Qt versions

`scripts/qt-toolchain.json` carries two versions. Windows and macOS resolve
`qtVersion` as an `EXACT` match: the build fails unless the audited 6.12.0 kit is
selected. Linux resolves `linuxQtMinimum` as a lower bound, so the 6.4.2 that
noble ships satisfies the contract.

The private module targets (`Qt6::GuiPrivate`) do not need a separate package on
Linux. Debian and Ubuntu define them inside the public module export
(`Qt6GuiTargets.cmake`) even though they ship no upstream
`Qt6GuiPrivateConfig.cmake`, so the Qt glue verifies the target instead of
resolving the missing package configuration.

## Presets

| Preset | Build type | Purpose |
|---|---|---|
| `snow-shot-linux-x64-debug` | Debug | Development with tests |
| `snow-shot-linux-x64-release` | Release | Optimised build for packaging |

```sh
cmake --preset snow-shot-linux-x64-debug
cmake --build --preset build-snow-shot-linux-x64-debug
```

The presets resolve codec dependencies from the repository vcpkg overlay. Bootstrap
vcpkg first; the image codec ports build from source and take a while:

```sh
git clone https://github.com/microsoft/vcpkg .tools/vcpkg
.tools/vcpkg/bootstrap-vcpkg.sh
```

Codec dependencies come from the `snow-shot` manifest feature. OpenCV is not
part of it on Linux because QR recognition is disabled, which avoids building
the contrib module the distribution does not package.

## Feature toggles

The Linux presets set these to `OFF`. Each defaults to `ON` on Windows and macOS,
so their behaviour is unchanged there.

| Option | Effect when `OFF` |
|---|---|
| `SNOW_SHOT_ENABLE_RECORDING` | Skips the recording Rust library and UI |
| `SNOW_SHOT_ENABLE_WEBCAM` | Skips camera capture |
| `SNOW_SHOT_ENABLE_OCR_PROCESS` | Skips building and installing the OCR worker |
| `SNOW_SHOT_ENABLE_QR_RECOGNITION` | Skips `find_package(OpenCV)` and QR models |
| `SNOW_SHOT_ENABLE_UPDATER` | Skips the self-update helper |

## Platform back ends

Linux-specific sources live in `snow_shot/src/platform/linux/`:

| Source | Behaviour |
|---|---|
| `selectedfiles.cpp` | Reports `Unavailable`; no cross-desktop selection protocol |
| `memoryoptimization.cpp` | Trims through `malloc_trim`, reads `/proc/vmstat` for pressure |
| `screenshotwindownames.cpp` | Reads `_NET_WM_NAME` and `WM_CLASS` over XCB |
| `windowcaptureexclusion.cpp` | Reports unsupported; X11 has no compositor exclusion |

Global shortcuts, the global mouse back end, and the file manager back end keep
their `Unsupported*` fallbacks until an X11 implementation exists. Capture
itself runs through the Rust backend, which still returns an unsupported marker
on Linux; that is the next piece of work.

## Tests

Run only the tests that cover a change:

```sh
ctest --preset test-snow-shot-linux-x64-debug -R 'snow-shot-settings'
```

The test preset excludes the `interactive`, `e2e`, `benchmark`, and `windows`
labels so Win32-only tests do not run.
