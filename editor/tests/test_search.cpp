#include "panels/search.hpp"
#include "tests/check.hpp"

namespace voxel::editor::test {

void test_search() {
    VOXEL_CHECK(subsequence_score("", "anything").has_value());
    VOXEL_CHECK(!subsequence_score("a", "").has_value());
    VOXEL_CHECK(matches_query("lamp", "vox/lamppost.vox"));
    VOXEL_CHECK(matches_query("vlp", "vox/lamppost.vox"));
    VOXEL_CHECK(!matches_query("zzz", "vox/lamppost.vox"));
    VOXEL_CHECK(matches_query("LAMP", "vox/lamppost.vox"));

    const std::optional<float> contiguous =
        subsequence_score("lamp", "lamppost.vox");
    const std::optional<float> scattered =
        subsequence_score("lamp", "loud_amplifier.vox");
    VOXEL_CHECK(contiguous.has_value() && scattered.has_value() &&
                *contiguous > *scattered);

    const std::optional<float> shortest =
        subsequence_score("crate", "crate.vox");
    const std::optional<float> longest =
        subsequence_score("crate", "props/wooden/crate_large.vox");
    VOXEL_CHECK(shortest.has_value() && longest.has_value() &&
                *shortest > *longest);

    const std::optional<float> word_start =
        subsequence_score("c", "props/crate.vox");
    const std::optional<float> mid_word =
        subsequence_score("c", "props/barrack.vox");
    VOXEL_CHECK(word_start.has_value() && mid_word.has_value() &&
                *word_start > *mid_word);
}

} // namespace voxel::editor::test
