#include "session/socket.hpp"

#include <array>
#include <cstddef>
#include <string>
#include <utility>

#ifdef _WIN32
#include <winsock2.h>
#include <ws2tcpip.h>
using SocketHandle = SOCKET;
#else
#include <arpa/inet.h>
#include <cerrno>
#include <fcntl.h>
#include <netinet/in.h>
#include <sys/socket.h>
#include <unistd.h>
using SocketHandle = int;
#endif

namespace voxel::authoring {
namespace {

constexpr std::uintptr_t no_handle = static_cast<std::uintptr_t>(-1);

/**
 * @brief Converts the stored handle value to the native socket type.
 * @param handle Stored handle.
 */
[[nodiscard]] SocketHandle native(std::uintptr_t handle) noexcept {
    return static_cast<SocketHandle>(handle);
}

/** @brief Initializes the socket library once per process; a no-op outside
 * Windows. */
void start_sockets() {
#ifdef _WIN32
    static const bool started = [] {
        WSADATA data{};
        return WSAStartup(MAKEWORD(2, 2), &data) == 0;
    }();
    static_cast<void>(started);
#endif
}

/**
 * @brief Closes a native socket handle, ignoring the no-handle sentinel.
 * @param handle Stored handle.
 */
void close_handle(std::uintptr_t handle) {
    if (handle == no_handle) {
        return;
    }
#ifdef _WIN32
    closesocket(native(handle));
#else
    ::close(native(handle));
#endif
}

/**
 * @brief Puts a native socket into non-blocking mode.
 * @param handle Stored handle.
 */
void set_non_blocking(std::uintptr_t handle) {
#ifdef _WIN32
    u_long mode = 1;
    ioctlsocket(native(handle), FIONBIO, &mode);
#else
    const int flags = fcntl(native(handle), F_GETFL, 0);
    fcntl(native(handle), F_SETFL, flags | O_NONBLOCK);
#endif
}

/** @brief Tells whether the last socket error means the operation would block.
 */
[[nodiscard]] bool would_block() {
#ifdef _WIN32
    return WSAGetLastError() == WSAEWOULDBLOCK;
#else
    return errno == EAGAIN || errno == EWOULDBLOCK;
#endif
}

/** @brief Describes the last socket error as text. */
[[nodiscard]] std::string last_error() {
#ifdef _WIN32
    return "socket error " + std::to_string(WSAGetLastError());
#else
    return "socket error " + std::to_string(errno);
#endif
}

} // namespace

Socket::Socket(std::uintptr_t handle) noexcept : handle_{handle} {}

Socket::~Socket() {
    close();
}

Socket::Socket(Socket&& other) noexcept
    : handle_{std::exchange(other.handle_, no_handle)},
      buffer_{std::move(other.buffer_)} {}

Socket& Socket::operator=(Socket&& other) noexcept {
    if (this != &other) {
        close();
        handle_ = std::exchange(other.handle_, no_handle);
        buffer_ = std::move(other.buffer_);
    }
    return *this;
}

Socket Socket::connect(std::uint16_t port, std::string& error) {
    start_sockets();
    const SocketHandle handle = ::socket(AF_INET, SOCK_STREAM, 0);
    if (handle == static_cast<SocketHandle>(-1)) {
        error = last_error();
        return Socket{};
    }
    sockaddr_in address{};
    address.sin_family = AF_INET;
    address.sin_port = htons(port);
    address.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    if (::connect(handle, reinterpret_cast<sockaddr*>(&address),
                  sizeof(address)) != 0) {
        error = last_error();
        close_handle(static_cast<std::uintptr_t>(handle));
        return Socket{};
    }
    return Socket::adopt(static_cast<std::uintptr_t>(handle));
}

bool Socket::valid() const noexcept {
    return handle_ != no_handle;
}

Socket Socket::adopt(std::uintptr_t handle) noexcept {
    return Socket{handle};
}

bool Socket::send_line(std::string_view text, std::string& error) const {
    if (!valid()) {
        error = "the connection is closed";
        return false;
    }
    std::string payload{text};
    payload.push_back('\n');
    std::size_t sent = 0;
    while (sent < payload.size()) {
        const auto written = ::send(native(handle_), payload.data() + sent,
                                    static_cast<int>(payload.size() - sent), 0);
        if (written <= 0) {
            if (would_block()) {
                continue;
            }
            error = last_error();
            return false;
        }
        sent += static_cast<std::size_t>(written);
    }
    return true;
}

bool Socket::read_line(std::string& out, std::string* error) {
    const auto report = [error](std::string text) {
        if (error != nullptr) {
            *error = std::move(text);
        }
    };
    if (!valid()) {
        report("the connection is closed");
        return false;
    }
    while (true) {
        const std::size_t newline = buffer_.find('\n');
        if (newline != std::string::npos) {
            out = buffer_.substr(0, newline);
            buffer_.erase(0, newline + 1);
            return true;
        }
        std::array<char, 4096> chunk{};
        const auto read = ::recv(native(handle_), chunk.data(),
                                 static_cast<int>(chunk.size()), 0);
        if (read > 0) {
            buffer_.append(chunk.data(), static_cast<std::size_t>(read));
            continue;
        }
        if (read == 0) {
            report("the connection closed");
            return false;
        }
        if (would_block()) {
            continue;
        }
        report(last_error());
        return false;
    }
}

void Socket::close() {
    close_handle(handle_);
    handle_ = no_handle;
    buffer_.clear();
}

Listener::~Listener() {
    close();
}

bool Listener::listen(std::string& error) {
    start_sockets();
    const SocketHandle handle = ::socket(AF_INET, SOCK_STREAM, 0);
    if (handle == static_cast<SocketHandle>(-1)) {
        error = last_error();
        return false;
    }
    sockaddr_in address{};
    address.sin_family = AF_INET;
    address.sin_port = 0;
    address.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    if (::bind(handle, reinterpret_cast<sockaddr*>(&address),
               sizeof(address)) != 0) {
        error = last_error();
        close_handle(static_cast<std::uintptr_t>(handle));
        return false;
    }
    if (::listen(handle, 4) != 0) {
        error = last_error();
        close_handle(static_cast<std::uintptr_t>(handle));
        return false;
    }
    sockaddr_in bound{};
#ifdef _WIN32
    int length = sizeof(bound);
#else
    socklen_t length = sizeof(bound);
#endif
    if (::getsockname(handle, reinterpret_cast<sockaddr*>(&bound), &length) !=
        0) {
        error = last_error();
        close_handle(static_cast<std::uintptr_t>(handle));
        return false;
    }
    port_ = ntohs(bound.sin_port);
    handle_ = static_cast<std::uintptr_t>(handle);
    set_non_blocking(handle_);
    return true;
}

std::uint16_t Listener::port() const noexcept {
    return port_;
}

bool Listener::listening() const noexcept {
    return handle_ != no_handle;
}

std::optional<Socket> Listener::accept() const {
    if (!listening()) {
        return std::nullopt;
    }
    const SocketHandle accepted = ::accept(native(handle_), nullptr, nullptr);
    if (accepted == static_cast<SocketHandle>(-1)) {
        return std::nullopt;
    }
    return Socket::adopt(static_cast<std::uintptr_t>(accepted));
}

void Listener::close() {
    close_handle(handle_);
    handle_ = no_handle;
    port_ = 0;
}

} // namespace voxel::authoring
