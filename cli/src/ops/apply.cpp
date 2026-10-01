#include "command/dispatch.hpp"
#include "command/workspace.hpp"
#include "document/document_edit.hpp"
#include "ops/ops.hpp"

#include <fstream>
#include <sstream>
#include <utility>
#include <vector>

namespace voxel::cli {
namespace {

/**
 * @brief Splits a line into tokens at spaces and tabs, keeping double-quoted
 * text together.
 * @param line The line.
 */
[[nodiscard]] std::vector<std::string> split_line(std::string_view line) {
    std::vector<std::string> tokens;
    std::string current;
    bool quoted = false;
    bool started = false;
    for (const char character : line) {
        if (character == '"') {
            quoted = !quoted;
            started = true;
            continue;
        }
        if (!quoted && (character == ' ' || character == '\t')) {
            if (started) {
                tokens.push_back(std::move(current));
                current.clear();
                started = false;
            }
            continue;
        }
        current.push_back(character);
        started = true;
    }
    if (started) {
        tokens.push_back(std::move(current));
    }
    return tokens;
}

/**
 * @brief Removes leading and trailing spaces, tabs and carriage returns.
 * @param text The text to trim.
 */
[[nodiscard]] std::string_view trimmed(std::string_view text) noexcept {
    while (!text.empty() && (text.front() == ' ' || text.front() == '\t' ||
                             text.front() == '\r')) {
        text.remove_prefix(1);
    }
    while (!text.empty() &&
           (text.back() == ' ' || text.back() == '\t' || text.back() == '\r')) {
        text.remove_suffix(1);
    }
    return text;
}

} // namespace

OpResult apply_batch(Context& context, const Invocation& call) {
    const std::filesystem::path path =
        context.absolute(std::filesystem::path{call.argument(0)});
    std::ifstream stream{path, std::ios::binary};
    if (!stream) {
        return failed(ExitCode::Usage, "no_such_file",
                      "Could not read " + std::string{call.argument(0)},
                      std::string{call.argument(0)}, {});
    }
    std::ostringstream buffer;
    buffer << stream.rdbuf();
    const std::string text = buffer.str();

    std::vector<std::vector<std::string>> lines;
    std::size_t start = 0;
    while (start < text.size()) {
        std::size_t end = text.find('\n', start);
        if (end == std::string::npos) {
            end = text.size();
        }
        const std::string_view line =
            trimmed(std::string_view{text}.substr(start, end - start));
        start = end + 1;
        if (line.empty() || line.front() == '#') {
            continue;
        }
        lines.push_back(split_line(line));
    }

    Value applied = Value::array();
    Value out = Value::object();
    out.set("file", std::string{call.argument(0)});
    out.set("commands", static_cast<std::int64_t>(lines.size()));
    if (context.options().dry_run) {
        for (const std::vector<std::string>& tokens : lines) {
            std::string joined;
            for (const std::string& token : tokens) {
                if (!joined.empty()) {
                    joined.push_back(' ');
                }
                joined += token;
            }
            applied.push(Value::text(joined));
        }
        out.set("would_apply", std::move(applied));
        return dry_run(std::move(out), "Apply");
    }

    context.set_deferred_saves(true);
    for (std::size_t index = 0; index < lines.size(); ++index) {
        OpResult step = run_line(context, lines[index]);
        if (step.failure.has_value()) {
            context.set_deferred_saves(false);
            Failure problem = *step.failure;
            problem.message =
                "line " + std::to_string(index + 1) + ": " + problem.message;
            return failed(problem.code, problem.error, problem.message,
                          problem.address, problem.property);
        }
        applied.push(std::move(step.value));
    }
    context.set_deferred_saves(false);
    out.set("applied", std::move(applied));
    if (const std::optional<Failure> problem =
            context.collapse_open_history("Apply");
        problem.has_value()) {
        return failed(problem->code, problem->error, problem->message,
                      problem->address, problem->property);
    }
    if (const std::optional<Failure> problem = context.save_open_documents();
        problem.has_value()) {
        return failed(problem->code, problem->error, problem->message,
                      problem->address, problem->property);
    }
    out.set("command", "Apply");
    return fields(std::move(out));
}

} // namespace voxel::cli
