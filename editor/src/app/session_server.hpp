#pragma once

#include "app/authoring.hpp"
#include "session/session.hpp"
#include "session/socket.hpp"

#include "json/value.hpp"
#include <filesystem>
#include <string>

namespace voxel::editor {

class ConsoleLog;

/** @brief Loopback server that lets the command line attach to the editor and
 * edit its open documents. */
class SessionServer final {
  public:
    /** @brief Creates a stopped server. */
    SessionServer() = default;
    /** @brief Stops the server. */
    ~SessionServer();

    SessionServer(SessionServer&&) = delete;
    SessionServer& operator=(SessionServer&&) = delete;
    SessionServer(const SessionServer&) = delete;
    SessionServer& operator=(const SessionServer&) = delete;

    /**
     * @brief Starts listening and publishes the session file for the project.
     * @param root Project root directory.
     * @param console Console that reports the outcome.
     */
    void start(const std::filesystem::path& root, ConsoleLog& console);
    /** @brief Stops listening and removes the session file. */
    void stop();

    /**
     * @brief Sets whether attached edits are accepted.
     * @param allowed True to accept requests.
     */
    void set_allowed(bool allowed) noexcept;
    /** @brief Tells whether attached edits are accepted. */
    [[nodiscard]] bool allowed() const noexcept;
    /** @brief Tells whether the server is listening. */
    [[nodiscard]] bool listening() const noexcept;
    /** @brief Returns the listening port. */
    [[nodiscard]] std::uint16_t port() const noexcept;
    /** @brief Returns the session name published to clients. */
    [[nodiscard]] const std::string& name() const noexcept;
    /** @brief Returns the number of requests served so far. */
    [[nodiscard]] std::size_t served() const noexcept;

    /**
     * @brief Accepts pending connections and answers the requests they carry;
     * call once per frame.
     * @param documents Open documents that requests edit.
     * @param asset_root Project asset root.
     * @param console Console that reports activity.
     */
    void poll(DocumentList& documents, const std::filesystem::path& asset_root,
              ConsoleLog& console);

    /**
     * @brief Executes one request against the open documents.
     * @param documents Open documents.
     * @param asset_root Project asset root.
     * @param request Decoded request.
     * @param console Console that reports activity.
     * @return The response value.
     */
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
