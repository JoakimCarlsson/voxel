#include "document/command.hpp"

#include <utility>

namespace voxel::authoring {
namespace {

void replace_entity(DocumentState& state, const EntityRecord& value) {
    for (EntityRecord& entity : state.content.entities) {
        if (entity.id == value.id) {
            entity = value;
            return;
        }
    }
}

void replace_instance(DocumentState& state, const PrefabInstanceRecord& value) {
    for (PrefabInstanceRecord& instance : state.content.instances) {
        if (instance.id == value.id) {
            instance = value;
            return;
        }
    }
}

} // namespace

SetEntityCommand::SetEntityCommand(EntityRecord before, EntityRecord after,
                                   std::string name, DocumentChange change)
    : before_{std::move(before)}, after_{std::move(after)},
      name_{std::move(name)}, change_{change} {}

std::string_view SetEntityCommand::name() const noexcept {
    return name_;
}

DocumentChange SetEntityCommand::change() const noexcept {
    return change_;
}

Guid SetEntityCommand::touched() const noexcept {
    return after_.id;
}

void SetEntityCommand::redo(DocumentState& state) {
    replace_entity(state, after_);
}

void SetEntityCommand::undo(DocumentState& state) {
    replace_entity(state, before_);
}

SetInstanceCommand::SetInstanceCommand(PrefabInstanceRecord before,
                                       PrefabInstanceRecord after,
                                       std::string name, DocumentChange change)
    : before_{std::move(before)}, after_{std::move(after)},
      name_{std::move(name)}, change_{change} {}

std::string_view SetInstanceCommand::name() const noexcept {
    return name_;
}

DocumentChange SetInstanceCommand::change() const noexcept {
    return change_;
}

Guid SetInstanceCommand::touched() const noexcept {
    return after_.id;
}

void SetInstanceCommand::redo(DocumentState& state) {
    replace_instance(state, after_);
}

void SetInstanceCommand::undo(DocumentState& state) {
    replace_instance(state, before_);
}

ReplaceStateCommand::ReplaceStateCommand(DocumentState after, std::string name,
                                         Guid focus)
    : after_{std::move(after)}, name_{std::move(name)}, focus_{focus} {}

std::string_view ReplaceStateCommand::name() const noexcept {
    return name_;
}

DocumentChange ReplaceStateCommand::change() const noexcept {
    return DocumentChange::Structure;
}

Guid ReplaceStateCommand::touched() const noexcept {
    return focus_;
}

void ReplaceStateCommand::redo(DocumentState& state) {
    before_ = state;
    state = after_;
}

void ReplaceStateCommand::undo(DocumentState& state) {
    state = before_;
}

SetSettingsCommand::SetSettingsCommand(SceneSettings after, std::string name)
    : after_{after}, name_{std::move(name)} {}

std::string_view SetSettingsCommand::name() const noexcept {
    return name_;
}

DocumentChange SetSettingsCommand::change() const noexcept {
    return DocumentChange::Structure;
}

Guid SetSettingsCommand::touched() const noexcept {
    return {};
}

void SetSettingsCommand::redo(DocumentState& state) {
    before_ = state.settings;
    state.settings = after_;
}

void SetSettingsCommand::undo(DocumentState& state) {
    state.settings = before_;
}

} // namespace voxel::authoring
