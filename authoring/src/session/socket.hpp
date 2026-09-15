#pragma once

#include <cstdint>
#include <optional>
#include <string>
#include <string_view>

namespace voxel::authoring {

class Socket final {
  public:
    Socket() = default;
    ~Socket();

    Socket(Socket&& other) noexcept;
    Socket& operator=(Socket&& other) noexcept;
    Socket(const Socket&) = delete;
    Socket& operator=(const Socket&) = delete;

    [[nodiscard]] static Socket connect(std::uint16_t port, std::string& error);

    [[nodiscard]] bool valid() const noexcept;
    [[nodiscard]] bool send_line(std::string_view text,
                                 std::string& error) const;
    [[nodiscard]] bool read_line(std::string& out, std::string* error);
    void close();

    [[nodiscard]] static Socket adopt(std::uintptr_t handle) noexcept;

  private:
    explicit Socket(std::uintptr_t handle) noexcept;

    std::uintptr_t handle_{static_cast<std::uintptr_t>(-1)};
    std::string buffer_;
};

class Listener final {
  public:
    Listener() = default;
    ~Listener();

    Listener(Listener&&) = delete;
    Listener& operator=(Listener&&) = delete;
    Listener(const Listener&) = delete;
    Listener& operator=(const Listener&) = delete;

    [[nodiscard]] bool listen(std::string& error);
    [[nodiscard]] std::uint16_t port() const noexcept;
    [[nodiscard]] std::optional<Socket> accept() const;
    [[nodiscard]] bool listening() const noexcept;
    void close();

  private:
    std::uintptr_t handle_{static_cast<std::uintptr_t>(-1)};
    std::uint16_t port_{};
};

} // namespace voxel::authoring
