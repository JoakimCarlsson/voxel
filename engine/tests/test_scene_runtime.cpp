#include "tests/check.hpp"
#include "tests/document_fixtures.hpp"

#include <memory>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>
#include <voxel/app.hpp>
#include <voxel/behavior.hpp>
#include <voxel/scene.hpp>
#include <voxel/scene_runtime.hpp>

namespace voxel::test {
namespace {

struct Trace {
    std::vector<std::string> events;
};

Trace& trace() {
    static Trace value;
    return value;
}

class Probe final : public Behavior {
  public:
    void apply_property(std::string_view key,
                        const PropertyValue& value) override {
        if (key == "speed") {
            speed_ = value.number;
        }
        if (key == "label") {
            label_ = value.text;
        }
        if (key == "valid") {
            valid_ = value.boolean;
        }
    }

    void apply_entity(std::string_view key, EntityHandle target) override {
        if (key == "target") {
            target_ = target;
        }
    }

    [[nodiscard]] bool validate(std::string& error) const override {
        if (!valid_) {
            error = "the probe was told to fail";
            return false;
        }
        return true;
    }

    void initialize() override {
        trace().events.push_back("init " + label_);
        runtime().subscribe_contacts(*this);
        runtime().subscribe_voxel_destruction(*this);
    }

    void enable() override {
        trace().events.push_back("enable " + label_);
    }

    void disable() override {
        trace().events.push_back("disable " + label_);
    }

    void update(const FrameInfo&) override {
        ++updates_;
    }

    void fixed_update(const FixedFrameInfo&) override {
        ++steps_;
    }

    void contact(const ContactEvent&) override {
        ++contacts_;
    }

    void destroy() override {
        trace().events.push_back("destroy " + label_);
    }

    [[nodiscard]] float speed() const noexcept {
        return speed_;
    }
    [[nodiscard]] EntityHandle target() const noexcept {
        return target_;
    }
    [[nodiscard]] int updates() const noexcept {
        return updates_;
    }
    [[nodiscard]] int steps() const noexcept {
        return steps_;
    }
    [[nodiscard]] int contacts() const noexcept {
        return contacts_;
    }

  private:
    std::string label_;
    float speed_{};
    bool valid_{true};
    EntityHandle target_{};
    int updates_{};
    int steps_{};
    int contacts_{};
};

void register_probe(ComponentRegistry& registry) {
    ComponentTypeDescriptor type;
    type.key = "game.probe";
    type.label = "Probe";
    PropertyDescriptor speed;
    speed.key = "speed";
    speed.type = PropertyType::Float;
    speed.default_value = make_float(1.0F);
    type.properties.push_back(std::move(speed));
    PropertyDescriptor label;
    label.key = "label";
    label.type = PropertyType::String;
    label.default_value = make_string({});
    type.properties.push_back(std::move(label));
    PropertyDescriptor valid;
    valid.key = "valid";
    valid.type = PropertyType::Bool;
    valid.default_value = make_bool(true);
    type.properties.push_back(std::move(valid));
    PropertyDescriptor target;
    target.key = "target";
    target.type = PropertyType::EntityRef;
    target.default_value = make_entity_ref(EntityReference{});
    type.properties.push_back(std::move(target));
    registry.add_behavior(std::move(type),
                          [] { return std::make_unique<Probe>(); });
}

[[nodiscard]] ComponentRecord probe_record(std::string label, float speed,
                                           Guid target, bool valid = true) {
    ComponentRecord record;
    record.id = generate_guid();
    record.type = "game.probe";
    record.set("speed", make_float(speed));
    record.set("label", make_string(std::move(label)));
    record.set("valid", make_bool(valid));
    record.set("target", make_entity_ref(EntityReference{{}, target}));
    return record;
}

} // namespace

void test_scene_runtime() {
    Fixture fixture;
    register_probe(fixture.registry);
    Scene scene;
    SceneRuntime runtime{scene, fixture.assets, fixture.registry};

    SceneAsset asset;
    EntityRecord host = make_entity("Host");
    EntityRecord partner = make_entity("Partner");
    host.components.push_back(probe_record("host", 2.5F, partner.id));
    partner.components.push_back(probe_record("partner", 1.0F, host.id));
    const Guid host_id = host.id;
    const Guid partner_id = partner.id;
    asset.content.entities.push_back(std::move(host));
    asset.content.entities.push_back(std::move(partner));
    asset.settings.environment.exposure = 1.25F;

    trace().events.clear();
    runtime.load(asset);
    VOXEL_CHECK(runtime.loaded());
    VOXEL_CHECK(runtime.error().empty());
    VOXEL_CHECK(approx(scene.environment().exposure(), 1.25F));
    VOXEL_CHECK(trace().events.size() == 4);
    VOXEL_CHECK(trace().events[0].starts_with("init"));
    VOXEL_CHECK(trace().events[1].starts_with("init"));
    VOXEL_CHECK(trace().events[2].starts_with("enable"));

    const EntityHandle host_entity = scene.find_entity({}, "Host");
    const EntityHandle partner_entity = scene.find_entity({}, "Partner");
    VOXEL_CHECK(host_entity.valid() && partner_entity.valid());

    auto* host_probe =
        dynamic_cast<Probe*>(runtime.find_behavior(host_entity, "game.probe"));
    auto* partner_probe = dynamic_cast<Probe*>(
        runtime.find_behavior(partner_entity, "game.probe"));
    VOXEL_CHECK(host_probe != nullptr && partner_probe != nullptr);
    if (host_probe == nullptr || partner_probe == nullptr) {
        return;
    }
    VOXEL_CHECK(approx(host_probe->speed(), 2.5F));
    VOXEL_CHECK(host_probe->target() == partner_entity);
    VOXEL_CHECK(partner_probe->target() == host_entity);
    VOXEL_CHECK(runtime.find_behaviors(host_entity, "game.probe").size() == 1);
    VOXEL_CHECK(runtime.find_behavior(host_probe->component_id()) ==
                host_probe);

    FrameInfo frame{};
    runtime.update(frame);
    FixedFrameInfo step{};
    runtime.fixed_update(step);
    VOXEL_CHECK(host_probe->updates() == 1);
    VOXEL_CHECK(host_probe->steps() == 1);

    scene.set_entity_active(host_entity, false);
    trace().events.clear();
    runtime.update(frame);
    VOXEL_CHECK(trace().events.size() == 1);
    VOXEL_CHECK(trace().events.front() == "disable host");
    VOXEL_CHECK(host_probe->updates() == 1);
    scene.set_entity_active(host_entity, true);
    runtime.update(frame);
    VOXEL_CHECK(host_probe->updates() == 2);

    runtime.after_physics_step();
    VOXEL_CHECK(runtime.contacts().empty());
    VOXEL_CHECK(runtime.destructions().empty());

    VOXEL_CHECK(host_probe->component_id() < partner_probe->component_id() ||
                host_entity.index < partner_entity.index);

    trace().events.clear();
    runtime.queue_destroy(partner_entity);
    runtime.structural_boundary();
    VOXEL_CHECK(!scene.has_entity(partner_entity));
    VOXEL_CHECK(trace().events.size() == 2);
    VOXEL_CHECK(trace().events.front() == "disable partner");
    VOXEL_CHECK(trace().events.back() == "destroy partner");
    VOXEL_CHECK(runtime.find_behavior(partner_entity, "game.probe") == nullptr);

    PrefabAsset prefab;
    prefab.id = generate_guid();
    EntityRecord spawned = make_entity("Spawned");
    spawned.components.push_back(probe_record("spawned", 3.0F, Guid{}));
    prefab.content.entities.push_back(std::move(spawned));
    const Guid prefab_id = prefab.id;
    fixture.assets.add_prefab("prefabs/probe.prefab", std::move(prefab));

    SpawnRequest request;
    request.prefab = AssetReference{prefab_id, "prefabs/probe.prefab"};
    request.name = "Spawned root";
    const SpawnToken token = runtime.spawn(request);
    VOXEL_CHECK(token.valid());
    VOXEL_CHECK(runtime.spawn_result(token).state == SpawnState::Pending);
    const int before_updates = host_probe->updates();
    runtime.update(frame);
    VOXEL_CHECK(host_probe->updates() == before_updates + 1);

    runtime.structural_boundary();
    const SpawnResult result = runtime.spawn_result(token);
    VOXEL_CHECK(result.state == SpawnState::Succeeded);
    VOXEL_CHECK(result.root.valid());

    const EntityHandle spawned_entity =
        scene.find_entity(result.root, "Spawned");
    auto* spawned_probe = dynamic_cast<Probe*>(
        runtime.find_behavior(spawned_entity, "game.probe"));
    VOXEL_CHECK(spawned_probe != nullptr);
    VOXEL_CHECK(spawned_probe == nullptr || spawned_probe->updates() == 0);
    runtime.update(frame);
    VOXEL_CHECK(spawned_probe == nullptr || spawned_probe->updates() == 1);

    SpawnRequest bad;
    bad.prefab = AssetReference{generate_guid(), "prefabs/missing.prefab"};
    const SpawnToken bad_token = runtime.spawn(bad);
    runtime.structural_boundary();
    VOXEL_CHECK(runtime.spawn_result(bad_token).state == SpawnState::Failed);
    VOXEL_CHECK(!runtime.spawn_result(bad_token).message.empty());

    const EntityHandle spawned_root = result.root;
    trace().events.clear();
    scene.destroy_entity(spawned_root);
    runtime.structural_boundary();
    VOXEL_CHECK(trace().events.size() == 2);
    VOXEL_CHECK(trace().events.back() == "destroy spawned");
    VOXEL_CHECK(runtime.find_behavior(spawned_entity, "game.probe") == nullptr);

    SceneAsset replacement;
    EntityRecord only = make_entity("Only");
    only.components.push_back(probe_record("only", 1.0F, Guid{}));
    replacement.content.entities.push_back(std::move(only));
    runtime.queue_scene(std::move(replacement));
    runtime.structural_boundary();
    VOXEL_CHECK(runtime.loaded());
    VOXEL_CHECK(!scene.has_entity(host_entity));
    VOXEL_CHECK(scene.find_entity({}, "Only").valid());

    SceneAsset rejected;
    EntityRecord failing = make_entity("Failing");
    failing.components.push_back(probe_record("failing", 1.0F, Guid{}, false));
    rejected.content.entities.push_back(std::move(failing));
    runtime.load(rejected);
    VOXEL_CHECK(!runtime.loaded());
    VOXEL_CHECK(!runtime.error().empty());
    VOXEL_CHECK(scene.entities().empty());

    ComponentTypeDescriptor plural;
    plural.key = "game.many";
    plural.label = "Many";
    plural.allow_multiple = true;
    fixture.registry.add_behavior(std::move(plural),
                                  [] { return std::make_unique<Probe>(); });

    SceneAsset several;
    EntityRecord busy = make_entity("Busy");
    ComponentRecord one;
    one.id = generate_guid();
    one.type = "game.many";
    ComponentRecord two;
    two.id = generate_guid();
    two.type = "game.many";
    const Guid second_component = two.id;
    busy.components.push_back(std::move(one));
    busy.components.push_back(std::move(two));
    several.content.entities.push_back(std::move(busy));
    runtime.load(several);
    VOXEL_CHECK(runtime.loaded());

    const EntityHandle busy_entity = scene.find_entity({}, "Busy");
    VOXEL_CHECK(runtime.find_behaviors(busy_entity, "game.many").size() == 2);
    VOXEL_CHECK(throws<std::runtime_error>([&] {
        static_cast<void>(runtime.find_behavior(busy_entity, "game.many"));
    }));
    VOXEL_CHECK(runtime.find_behavior(second_component) != nullptr);

    runtime.unload();
    VOXEL_CHECK(scene.entities().empty());
    VOXEL_CHECK(!runtime.loaded());

    static_cast<void>(host_id);
    static_cast<void>(partner_id);
}

} // namespace voxel::test
