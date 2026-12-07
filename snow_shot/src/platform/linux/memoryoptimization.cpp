#include "snow_shot/runtime/memoryoptimizationcontroller.h"

#include <QDebug>
#include <malloc.h>
#include <unistd.h>

#include <cstdio>

namespace snow_shot::runtime {
namespace {
// Linux exposes memory pressure as a kernel stall counter, not a one-shot flag:
// /proc/vmstat grows `allocstall` entries when direct reclaim had to run, which
// is the closest analogue to Windows' low-memory notification.
bool readAllocStalls(std::uint64_t& out) {
    std::FILE* file = std::fopen("/proc/vmstat", "re");
    if (file == nullptr)
        return false;
    char line[256];
    bool found = false;
    while (std::fgets(line, sizeof(line), file) != nullptr) {
        unsigned long long value = 0;
        if (std::sscanf(line, "allocstall %llu", &value) == 1) {
            out = value;
            found = true;
            break;
        }
    }
    std::fclose(file);
    return found;
}

// Resident set size is the Linux analogue of a private working set: it is what
// the kernel charges to the process and what a trim is expected to shrink.
std::optional<ProcessMemorySample> sampleFromProc() {
    std::FILE* file = std::fopen("/proc/self/statm", "re");
    if (file == nullptr)
        return std::nullopt;
    unsigned long long total = 0;
    unsigned long long resident = 0;
    const int read = std::fscanf(file, "%llu %llu", &total, &resident);
    std::fclose(file);
    if (read != 2)
        return std::nullopt;
    const long pageSize = ::sysconf(_SC_PAGESIZE);
    if (pageSize <= 0)
        return std::nullopt;
    return ProcessMemorySample{resident * static_cast<std::uint64_t>(pageSize), 0};
}

class LinuxMemoryBackend {
  public:
    std::optional<bool> lowMemory() {
        // Report pressure only when new stalls appeared since the last query, so
        // a single historical stall does not keep the controller permanently hot.
        std::uint64_t stalls = 0;
        if (!readAllocStalls(stalls))
            return std::nullopt;
        const bool pressured = m_lastStalls && stalls > *m_lastStalls;
        m_lastStalls = stalls;
        return pressured;
    }

    std::optional<ProcessMemorySample> sample() {
        return sampleFromProc();
    }

  private:
    std::optional<std::uint64_t> m_lastStalls;
};
} // namespace

MemoryOptimizationController::Options nativeMemoryOptimizationOptions() {
    MemoryOptimizationController::Options options;
    auto backend = std::make_shared<LinuxMemoryBackend>();
    options.lowMemory = [backend] { return backend->lowMemory(); };
    options.sample = [backend] { return backend->sample(); };
    options.trim = [] {
        // glibc returns freed arena pages to the kernel; other allocators expose
        // their own trim hooks, so treat a missing trim as a successful no-op.
        const int result = ::malloc_trim(0);
        return MemoryTrimResult{result != 0, 0, 0};
    };
    options.report = [](const MemoryTrimReport& report) {
        const auto elapsed = std::chrono::duration<double, std::milli>(report.duration).count();
        qInfo() << "Memory trim: pressure=" << report.lowMemory
                << "resident_before=" << report.before.memoryBytes
                << "resident_after="
                << (report.after ? QString::number(report.after->memoryBytes)
                                 : QStringLiteral("unavailable"))
                << "duration_ms=" << elapsed;
    };
    return options;
}

bool currentProcessOwnsForegroundWindow() {
    // X11 exposes the foreground window only through the window manager's
    // _NET_ACTIVE_WINDOW property, which this backend does not track yet. Report
    // false so the controller never trims while another application is focused.
    return false;
}
} // namespace snow_shot::runtime
