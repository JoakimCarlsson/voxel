#include "platform/process_memory.hpp"

#include <array>
#include <cstdio>
#include <cstdlib>
#include <unistd.h>

namespace voxel {

std::uint64_t resident_memory_bytes() noexcept {
    std::FILE* file = std::fopen("/proc/self/statm", "r");
    if (file == nullptr) {
        return 0;
    }
    std::array<char, 128> text{};
    const bool read =
        std::fgets(text.data(), static_cast<int>(text.size()), file) != nullptr;
    std::fclose(file);
    const long page_size = sysconf(_SC_PAGESIZE);
    if (!read || page_size <= 0) {
        return 0;
    }
    char* after_total = nullptr;
    static_cast<void>(std::strtoull(text.data(), &after_total, 10));
    char* after_resident = nullptr;
    const unsigned long long resident_pages =
        std::strtoull(after_total, &after_resident, 10);
    if (after_resident == after_total) {
        return 0;
    }
    return resident_pages * static_cast<std::uint64_t>(page_size);
}

} // namespace voxel
