#include "platform/dir_watch.hpp"

namespace voxel {

std::unique_ptr<DirWatch> make_dir_watch(const std::filesystem::path&,
                                         const DirWatchFilter&) {
    return nullptr;
}

} // namespace voxel
