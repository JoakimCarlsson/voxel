#include "app/session_server.hpp"

#include "app/console_log.hpp"
#include "authoring/bridge.hpp"

#include <string>
#include <utility>
#include <vector>
#include <voxel/desktop.hpp>

namespace voxel::editor {
namespace {

/** Wire code of an event that raises the window. */
constexpr std::uint8_t event_raise_window = 0;
/** Wire code of an informational message. */
constexpr std::uint8_t event_info = 1;

/**
 * @brief Performs the events the server raised, in order.
 * @param reader Answer being read, positioned at the events.
 * @param console Console that receives the messages.
 */
void perform_events(ByteReader& reader, ConsoleLog& console) {
    const std::size_t count = reader.count();
    for (std::size_t index = 0; index < count; ++index) {
        const std::uint8_t kind = reader.u8();
        std::string text = reader.string();
        if (kind == event_raise_window) {
            raise_window();
        } else if (kind == event_info) {
            console.info(std::move(text));
        } else {
            console.warning(std::move(text));
        }
    }
}

} // namespace

SessionReply ask_session(std::uint16_t port, const std::string& request) {
    ByteWriter bytes;
    bytes.u32(port);
    bytes.string(request);
    const std::vector<std::uint8_t> answer = authoring::authoring_call(
        authoring::AuthoringOp::SessionAsk, 0, 0, bytes);
    ByteReader reader{answer};
    SessionReply reply;
    reply.accepted = reader.boolean();
    reply.text = reader.string();
    return reply;
}

SessionServer::SessionServer() : server_{voxel_authoring_server_create()} {}

SessionServer::~SessionServer() {
    voxel_authoring_server_close(server_);
}

void SessionServer::start(const std::filesystem::path& root,
                          ConsoleLog& console) {
    ByteWriter request;
    request.string(path_text(root));
    const std::vector<std::uint8_t> answer = authoring::authoring_call(
        authoring::AuthoringOp::ServerStart, 0, server_, request);
    ByteReader reader{answer};
    perform_events(reader, console);
    refresh_state();
}

void SessionServer::stop() {
    static_cast<void>(authoring::authoring_call(
        authoring::AuthoringOp::ServerStop, 0, server_, ByteWriter{}));
    refresh_state();
}

void SessionServer::set_allowed(bool allowed) {
    ByteWriter request;
    request.boolean(allowed);
    static_cast<void>(authoring::authoring_call(
        authoring::AuthoringOp::ServerSetAllowed, 0, server_, request));
    refresh_state();
}

bool SessionServer::allowed() const noexcept {
    return allowed_;
}

bool SessionServer::listening() const noexcept {
    return listening_;
}

std::uint16_t SessionServer::port() const noexcept {
    return port_;
}

const std::string& SessionServer::name() const noexcept {
    return name_;
}

std::size_t SessionServer::served() const noexcept {
    return served_;
}

void SessionServer::poll(authoring::DocumentList& documents,
                         const std::filesystem::path& asset_root,
                         ConsoleLog& console) {
    if (!listening_) {
        return;
    }
    ByteWriter request;
    request.string(path_text(asset_root));
    const std::vector<std::uint8_t> answer =
        authoring::authoring_call(authoring::AuthoringOp::ServerPoll,
                                  documents.token(), server_, request);
    ByteReader reader{answer};
    const bool served = reader.boolean();
    perform_events(reader, console);
    if (served) {
        documents.sync();
        refresh_state();
    }
}

void SessionServer::refresh_state() {
    const std::vector<std::uint8_t> answer = authoring::authoring_call(
        authoring::AuthoringOp::ServerState, 0, server_, ByteWriter{});
    ByteReader reader{answer};
    allowed_ = reader.boolean();
    listening_ = reader.boolean();
    port_ = static_cast<std::uint16_t>(reader.u32());
    name_ = reader.string();
    served_ = static_cast<std::size_t>(reader.u64());
}

} // namespace voxel::editor
