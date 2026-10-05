#include "session/session.hpp"

#include "json/value.hpp"
#include <fstream>
#include <sstream>
#include <system_error>
#include <voxel/project.hpp>

#ifdef _WIN32
#include <windows.h>
#else
#include <cerrno>
#include <csignal>
#endif

namespace voxel::authoring {

std::filesystem::path session_path(const std::filesystem::path& root) {
    return project_state_directory(root) / "session.json";
}

std::optional<SessionInfo> read_session(const std::filesystem::path& root) {
    std::ifstream stream{session_path(root), std::ios::binary};
    if (!stream) {
        return std::nullopt;
    }
    std::ostringstream buffer;
    buffer << stream.rdbuf();
    const std::optional<Value> parsed = read_json(buffer.str());
    if (!parsed.has_value()) {
        return std::nullopt;
    }
    SessionInfo info;
    if (const Value* name = parsed->find("name"); name != nullptr) {
        info.name = name->as_text();
    }
    if (const Value* pid = parsed->find("pid"); pid != nullptr) {
        info.pid = static_cast<std::uint64_t>(pid->as_int());
    }
    if (const Value* port = parsed->find("port"); port != nullptr) {
        info.port = static_cast<std::uint16_t>(port->as_int());
    }
    if (const Value* project = parsed->find("project"); project != nullptr) {
        info.project = project->as_text();
    }
    if (info.port == 0) {
        return std::nullopt;
    }
    return info;
}

bool write_session(const std::filesystem::path& root, const SessionInfo& info) {
    ensure_project_state_directory(root);
    Value out = Value::object();
    out.set("name", info.name);
    out.set("pid", static_cast<std::int64_t>(info.pid));
    out.set("port", static_cast<std::int64_t>(info.port));
    out.set("project", info.project);
    std::ofstream stream{session_path(root),
                         std::ios::binary | std::ios::trunc};
    if (!stream) {
        return false;
    }
    stream << write_json(out);
    return stream.good();
}

void remove_session(const std::filesystem::path& root) {
    std::error_code problem;
    std::filesystem::remove(session_path(root), problem);
}

bool process_running(std::uint64_t pid) noexcept {
    if (pid == 0) {
        return false;
    }
#ifdef _WIN32
    const HANDLE handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE,
                                      static_cast<DWORD>(pid));
    if (handle == nullptr) {
        return false;
    }
    DWORD code = 0;
    const bool queried = GetExitCodeProcess(handle, &code) != 0;
    CloseHandle(handle);
    return queried && code == STILL_ACTIVE;
#else
    return ::kill(static_cast<pid_t>(pid), 0) == 0 || errno == EPERM;
#endif
}

} // namespace voxel::authoring
