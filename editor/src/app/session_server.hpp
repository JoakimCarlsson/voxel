#pragma once

#include "app/authoring.hpp"
#include "session/session.hpp"
#include "session/socket.hpp"

#include "json/value.hpp"
#include <filesystem>
#include <string>

namespace voxel::editor {

class ConsoleLog;

class SessionServer final {
  public:
    SessionServer() = default;
    ~SessionServer();

    SessionServer(SessionServer&&) = delete;
    SessionServer& operator=(SessionServer&&) = delete;
    SessionServer(const SessionServer&) = delete;
    SessionServer& operator=(const SessionServer&) = delete;

    void start(const std::filesystem::path& root, ConsoleLog& console);
    void stop();

    void set_allowed(bool allowed) noexcept;
    [[nodiscard]] bool allowed() const noexcept;
    [[nodiscard]] bool listening() const noexcept;
    [[nodiscard]] std::uint16_t port() const noexcept;
    [[nodiscard]] const std::string& name() const noexcept;
    [[nodiscard]] std::size_t served() const noexcept;

    void poll(DocumentList& documents, const std::filesystem::path& asset_root,
              ConsoleLog& console);

    [[nodiscard]] authoring::Value
    handle(DocumentList& documents, const std::filesystem::path& asset_root,
           const authoring::Value& request, ConsoleLog& console);

  private:
    authoring::Listener listener_;
    std::filesystem::path root_;
    std::string name_;
    std::size_t served_{};
    bool allowed_{true};
};

} // namespace voxel::editor
