#pragma once

#include "app/authoring.hpp"

#include <cstddef>
#include <cstdint>
#include <filesystem>
#include <string>

namespace voxel::editor {

class ConsoleLog;

/** @brief What an attached session answered. */
struct SessionReply {
    bool accepted{false};
    std::string text;
};

/**
 * @brief Sends one request to the session listening on a loopback port and
 * waits for its reply; the server must be polled meanwhile.
 * @param port Port the session listens on.
 * @param request The request as JSON text.
 * @return Whether the session accepted it, then its result as one line of JSON
 * or the reason it refused.
 * @throws std::runtime_error When the request is not JSON.
 */
[[nodiscard]] SessionReply ask_session(std::uint16_t port,
                                       const std::string& request);

/** @brief Loopback server that lets the command line attach to the editor and
 * edit its open documents. The server lives in Rust and polls the list of open
 * documents there; this class starts it, polls it and reports what it did. */
class SessionServer final {
  public:
    /** @brief Creates a stopped server. */
    SessionServer();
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
    void set_allowed(bool allowed);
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
    void poll(authoring::DocumentList& documents,
              const std::filesystem::path& asset_root, ConsoleLog& console);

  private:
    /** @brief Reads the server's state back from Rust. */
    void refresh_state();

    std::uint64_t server_{};
    bool allowed_{true};
    bool listening_{false};
    std::uint16_t port_{};
    std::string name_;
    std::size_t served_{};
};

} // namespace voxel::editor
