#include "authoring/command.hpp"

#include "authoring/bridge.hpp"

#include <utility>

namespace voxel::authoring {
namespace {

/** Wire code of a set-entity command. */
constexpr std::uint8_t set_entity_code = 0;
/** Wire code of a set-instance command. */
constexpr std::uint8_t set_instance_code = 1;
/** Wire code of a replace-state command. */
constexpr std::uint8_t replace_state_code = 2;
/** Wire code of a set-settings command. */
constexpr std::uint8_t set_settings_code = 3;

} // namespace

SetEntityCommand::SetEntityCommand(EntityRecord before, EntityRecord after,
                                   std::string name, DocumentChange change)
    : before_{std::move(before)}, after_{std::move(after)},
      name_{std::move(name)}, change_{change} {}

void SetEntityCommand::encode(ByteWriter& out) const {
    out.u8(set_entity_code);
    put_entity_record(out, before_);
    put_entity_record(out, after_);
    out.string(name_);
    out.u8(static_cast<std::uint8_t>(change_));
}

SetInstanceCommand::SetInstanceCommand(PrefabInstanceRecord before,
                                       PrefabInstanceRecord after,
                                       std::string name, DocumentChange change)
    : before_{std::move(before)}, after_{std::move(after)},
      name_{std::move(name)}, change_{change} {}

void SetInstanceCommand::encode(ByteWriter& out) const {
    out.u8(set_instance_code);
    put_instance_record(out, before_);
    put_instance_record(out, after_);
    out.string(name_);
    out.u8(static_cast<std::uint8_t>(change_));
}

ReplaceStateCommand::ReplaceStateCommand(DocumentState after, std::string name,
                                         Guid focus)
    : after_{std::move(after)}, name_{std::move(name)}, focus_{focus} {}

void ReplaceStateCommand::encode(ByteWriter& out) const {
    out.u8(replace_state_code);
    put_state(out, Guid{}, after_.content, after_.settings);
    out.string(name_);
    out.guid(focus_);
}

SetSettingsCommand::SetSettingsCommand(SceneSettings after, std::string name)
    : after_{after}, name_{std::move(name)} {}

void SetSettingsCommand::encode(ByteWriter& out) const {
    out.u8(set_settings_code);
    put_state(out, Guid{}, EntityDocument{}, after_);
    out.string(name_);
}

} // namespace voxel::authoring
