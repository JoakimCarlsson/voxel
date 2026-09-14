#include "tests/check.hpp"
#include "tests/document_fixtures.hpp"

#include <memory>
#include <string>
#include <utility>
#include <vector>
#include <voxel/app.hpp>
#include <voxel/behavior.hpp>
#include <voxel/scene.hpp>
#include <voxel/scene_runtime.hpp>

namespace voxel::test {
namespace {

struct Watcher final : public Behavior {
    void initialize() override {
        runtime().subscribe_contacts(*this);
        runtime().subscribe_voxel_destruction(*this);
    }

    void contact(const ContactEvent& event) override {
        contacts.push_back(event);
    }

    std::vector<ContactEvent> contacts;
};

Watcher*& watcher() {
    static Watcher* value = nullptr;
    return value;
}

void register_watcher(ComponentRegistry& registry) {
    ComponentTypeDescriptor type;
    type.key = "game.watcher";
    type.label = "Watcher";
    registry.add_behavior(std::move(type), [] {
        auto created = std::make_unique<Watcher>();
        watcher() = created.get();
        return created;
    });
}

[[nodiscard]] EntityRecord falling_crate(const Fixture& fixture,
                                         std::string name, float height) {
    EntityRecord entity = make_entity(std::move(name));
    entity.transform.origin = Vec3{0.0F, height, 0.0F};
    entity.components.push_back(fixture.model_component());
    entity.components.push_back(fixture.body_component("dynamic"));
    ComponentRecord observer;
    observer.id = generate_guid();
    observer.type = "game.watcher";
    entity.components.push_back(std::move(observer));
    return entity;
}

[[nodiscard]] EntityRecord ground(const Fixture& fixture) {
    EntityRecord entity = make_entity("Ground");
    entity.components.push_back(fixture.model_component());
    entity.components.push_back(fixture.body_component("static"));
    return entity;
}

} // namespace

void test_scene_events() {
    Fixture fixture;
    register_watcher(fixture.registry);
    Scene scene;
    SceneRuntime runtime{scene, fixture.assets, fixture.registry};

    SceneAsset asset;
    asset.content.entities.push_back(ground(fixture));
    asset.content.entities.push_back(falling_crate(fixture, "Crate", 0.6F));
    watcher() = nullptr;
    runtime.load(asset);
    VOXEL_CHECK(runtime.loaded());
    VOXEL_CHECK(watcher() != nullptr);
    if (watcher() == nullptr) {
        return;
    }

    FixedFrameInfo step{};
    step.step_seconds = scene.physics().settings().fixed_step_seconds;
    bool saw_contact = false;
    for (int index = 0; index < 120 && !saw_contact; ++index) {
        runtime.fixed_update(step);
        scene.step_physics();
        runtime.after_physics_step();
        saw_contact = !runtime.contacts().empty();
    }
    VOXEL_CHECK(saw_contact);
    VOXEL_CHECK(!watcher()->contacts.empty());
    if (!watcher()->contacts.empty()) {
        const ContactEvent& first = watcher()->contacts.front();
        VOXEL_CHECK(first.phase == ContactPhase::Began);
        VOXEL_CHECK(first.first.valid() || first.second.valid());
    }

    runtime.unload();
    VOXEL_CHECK(scene.entities().empty());
}

} // namespace voxel::test
