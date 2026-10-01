#include "command/dispatch.hpp"

#include <cstdio>
#include <exception>
#include <filesystem>
#include <string>
#include <system_error>
#include <vector>

#ifdef _WIN32
#include <io.h>
#define VOXEL_ISATTY _isatty
#define VOXEL_FILENO _fileno
#else
#include <unistd.h>
#define VOXEL_ISATTY isatty
#define VOXEL_FILENO fileno
#endif

namespace {

/** @brief Reports whether standard output is a terminal. */
[[nodiscard]] bool stdout_is_terminal() {
    return VOXEL_ISATTY(VOXEL_FILENO(stdout)) != 0;
}

/**
 * @brief Writes text to a stream and flushes it.
 * @param stream The destination.
 * @param text The text; nothing happens when empty.
 */
void write_to(std::FILE* stream, const std::string& text) {
    if (text.empty()) {
        return;
    }
    std::fwrite(text.data(), 1, text.size(), stream);
    std::fflush(stream);
}

/**
 * @brief Runs the command line and prints events, the result and any failure.
 * @param argc The argument count.
 * @param argv The arguments.
 * @return The exit code.
 */
[[nodiscard]] int run(int argc, char** argv) {
    using namespace voxel::cli;

    std::vector<std::string> arguments;
    arguments.reserve(static_cast<std::size_t>(argc));
    for (int index = 1; index < argc; ++index) {
        arguments.emplace_back(argv[index]);
    }

    std::error_code failure;
    const std::filesystem::path working_directory =
        std::filesystem::current_path(failure);

    Format streaming = stdout_is_terminal() ? Format::Human : Format::Tsv;
    const auto listener = [&streaming](const Value& event) {
        write_to(stdout, render_event(event, streaming));
    };

    const Execution execution =
        execute(arguments, working_directory, stdout_is_terminal(), listener);
    streaming = execution.options.format;

    for (const Value& event : execution.result.events) {
        write_to(stdout, render_event(event, execution.options.format));
    }
    write_to(stdout, render(execution.result, execution.options.format,
                            execution.options.color));
    if (execution.result.failure.has_value()) {
        write_to(stderr, render_failure(*execution.result.failure,
                                        execution.options.format,
                                        execution.options.color));
    }
    return static_cast<int>(execution.result.code());
}

} // namespace

/**
 * @brief Runs the command line, turning an escaped exception into a general
 * failure.
 * @param argc The argument count.
 * @param argv The arguments.
 * @return The exit code.
 */
int main(int argc, char** argv) {
    try {
        return run(argc, argv);
    } catch (const std::exception& problem) {
        std::fprintf(stderr, "%s\n", problem.what());
        return static_cast<int>(voxel::cli::ExitCode::General);
    } catch (...) {
        std::fprintf(stderr, "The command failed\n");
        return static_cast<int>(voxel::cli::ExitCode::General);
    }
}
