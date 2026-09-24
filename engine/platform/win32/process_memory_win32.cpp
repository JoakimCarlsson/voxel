#include "platform/process_memory.hpp"

#include <psapi.h>
#include <windows.h>

namespace voxel {

std::uint64_t resident_memory_bytes() noexcept {
    PROCESS_MEMORY_COUNTERS counters{};
    if (GetProcessMemoryInfo(GetCurrentProcess(), &counters,
                             sizeof(counters)) == 0) {
        return 0;
    }
    return static_cast<std::uint64_t>(counters.WorkingSetSize);
}

} // namespace voxel
