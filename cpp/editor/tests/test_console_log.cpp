#include "app/console_log.hpp"
#include "tests/check.hpp"

namespace voxel::editor::test {

void test_console_log() {
    ConsoleLog log;
    VOXEL_CHECK(log.lines().empty());
    VOXEL_CHECK(log.error_count() == 0);

    log.info("hello");
    log.warning("careful");
    log.error("broken");
    VOXEL_CHECK(log.lines().size() == 3);
    VOXEL_CHECK(log.error_count() == 1);
    VOXEL_CHECK(log.lines()[0].level == LogLevel::Info);
    VOXEL_CHECK(log.lines()[2].level == LogLevel::Error);

    const std::uint64_t before = log.revision();
    log.append_stream(LogLevel::Game, "one\r\ntwo\n");
    VOXEL_CHECK(log.lines().size() == 5);
    VOXEL_CHECK(log.lines()[3].text == "one");
    VOXEL_CHECK(log.lines()[4].text == "two");
    VOXEL_CHECK(log.revision() > before);

    log.append_stream(LogLevel::Game, "partial");
    VOXEL_CHECK(log.lines().size() == 5);
    log.append_stream(LogLevel::Game, " line\n");
    VOXEL_CHECK(log.lines().size() == 6);
    VOXEL_CHECK(log.lines()[5].text == "partial line");
    VOXEL_CHECK(log.lines()[5].level == LogLevel::Game);

    log.success("done");
    VOXEL_CHECK(log.lines().back().level == LogLevel::Success);

    log.clear();
    VOXEL_CHECK(log.lines().empty());
    VOXEL_CHECK(log.error_count() == 0);

    for (int index = 0; index < 2500; ++index) {
        log.info("line");
    }
    VOXEL_CHECK(log.lines().size() <= 2000);
}

} // namespace voxel::editor::test
