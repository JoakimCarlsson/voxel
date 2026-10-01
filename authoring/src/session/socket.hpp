#pragma once

#include <cstdint>
#include <optional>
#include <string>
#include <string_view>

namespace voxel::authoring {

/** @brief A connected loopback TCP stream carrying newline-delimited text
 * lines. */
class Socket final {
  public:
    Socket() = default;
    /** @brief Closes the connection. */
    ~Socket();

    /** @brief Takes over the connection of another socket, leaving it invalid.
     */
    Socket(Socket&& other) noexcept;
    /** @brief Closes this connection and takes over that of another socket. */
    Socket& operator=(Socket&& other) noexcept;
    Socket(const Socket&) = delete;
    Socket& operator=(const Socket&) = delete;

    /**
     * @brief Connects to a listener on the loopback interface.
     * @param port TCP port to connect to.
     * @param error Receives the failure description.
     * @return A valid socket, or an invalid one on failure.
     */
    [[nodiscard]] static Socket connect(std::uint16_t port, std::string& error);

    /** @brief Tells whether the socket holds an open connection. */
    [[nodiscard]] bool valid() const noexcept;
    /**
     * @brief Sends text followed by a newline, blocking until it is all
     * written.
     * @param text Line to send, without the newline.
     * @param error Receives the failure description.
     * @return True when the whole line was sent.
     */
    [[nodiscard]] bool send_line(std::string_view text,
                                 std::string& error) const;
    /**
     * @brief Reads one line, blocking until a newline arrives; surplus bytes
     * stay buffered for the next call.
     * @param out Receives the line without its newline.
     * @param error Receives the failure description when not null.
     * @return True when a line was read, false on closure or error.
     */
    [[nodiscard]] bool read_line(std::string& out, std::string* error);
    /** @brief Closes the connection and discards buffered input. */
    void close();

    /**
     * @brief Wraps an already open native socket handle, taking ownership.
     * @param handle Native handle.
     */
    [[nodiscard]] static Socket adopt(std::uintptr_t handle) noexcept;

  private:
    /**
     * @brief Wraps a native handle without validation.
     * @param handle Native handle.
     */
    explicit Socket(std::uintptr_t handle) noexcept;

    std::uintptr_t handle_{static_cast<std::uintptr_t>(-1)};
    std::string buffer_;
};

/** @brief A non-blocking loopback TCP listener on an ephemeral port. */
class Listener final {
  public:
    Listener() = default;
    /** @brief Closes the listening socket. */
    ~Listener();

    Listener(Listener&&) = delete;
    Listener& operator=(Listener&&) = delete;
    Listener(const Listener&) = delete;
    Listener& operator=(const Listener&) = delete;

    /**
     * @brief Binds to an ephemeral loopback port and starts listening.
     * @param error Receives the failure description.
     * @return True on success; port then reports the chosen port.
     */
    [[nodiscard]] bool listen(std::string& error);
    /** @brief Returns the bound port, or 0 when not listening. */
    [[nodiscard]] std::uint16_t port() const noexcept;
    /**
     * @brief Accepts one pending connection without blocking.
     * @return The connection, or nullopt when none is pending or not listening.
     */
    [[nodiscard]] std::optional<Socket> accept() const;
    /** @brief Tells whether the listener is open. */
    [[nodiscard]] bool listening() const noexcept;
    /** @brief Closes the listener and clears the port. */
    void close();

  private:
    std::uintptr_t handle_{static_cast<std::uintptr_t>(-1)};
    std::uint16_t port_{};
};

} // namespace voxel::authoring
