#include "tests/check.hpp"
#include "tests/document_fixtures.hpp"

#include <array>
#include <string>
#include <utility>
#include <vector>
#include <voxel/entity_document.hpp>

namespace voxel::test {
namespace {

[[nodiscard]] bool same_guid_round_trip(Guid value) {
    const std::optional<Guid> parsed = guid_from_string(to_string(value));
    return parsed.has_value() && *parsed == value;
}

} // namespace

void test_entity_document() {
    VOXEL_CHECK(!Guid{}.valid());
    const Guid first = generate_guid();
    const Guid second = generate_guid();
    VOXEL_CHECK(first.valid() && second.valid() && first != second);
    VOXEL_CHECK(to_string(first).size() == 32);
    VOXEL_CHECK(same_guid_round_trip(first));
    VOXEL_CHECK(!guid_from_string("not a guid").has_value());

    const Fixture fixture;
    EntityDocument document = crate_document(fixture);
    const Guid crate = document.entities[0].id;
    const Guid flame = document.entities[1].id;

    VOXEL_CHECK(node_order(document).size() == 2);
    VOXEL_CHECK(child_nodes(document, Guid{}).size() == 1);
    VOXEL_CHECK(child_nodes(document, crate).front().id == flame);
    VOXEL_CHECK(subtree_nodes(document, crate).size() == 2);
    VOXEL_CHECK(is_ancestor(document, crate, flame));
    VOXEL_CHECK(!is_ancestor(document, flame, crate));
    VOXEL_CHECK(node_depth(document, flame) == 1);
    VOXEL_CHECK(approx(node_global_transform(document, flame).origin,
                       Vec3{0.0F, 1.0F, 0.0F}));

    set_node_name(document, crate, "Box");
    VOXEL_CHECK(node_name(document, crate) == "Box");

    Transform moved{};
    moved.origin = Vec3{5.0F, 0.0F, 0.0F};
    set_node_transform(document, crate, moved);
    VOXEL_CHECK(approx(node_global_transform(document, flame).origin,
                       Vec3{5.0F, 1.0F, 0.0F}));

    set_node_parent(document, flame, Guid{}, true);
    VOXEL_CHECK(
        approx(node_transform(document, flame).origin, Vec3{5.0F, 1.0F, 0.0F}));
    set_node_parent(document, flame, crate, true);
    VOXEL_CHECK(
        approx(node_transform(document, flame).origin, Vec3{0.0F, 1.0F, 0.0F}));

    set_node_parent(document, crate, flame, true);
    VOXEL_CHECK(node_parent(document, crate) == Guid{});

    EntityRecord& crate_record = *find_entity(document, crate);
    ComponentRecord behaviour;
    behaviour.id = generate_guid();
    behaviour.type = "game.door";
    behaviour.set("panel", make_entity_ref(EntityReference{{}, flame}));
    const Guid behaviour_id = behaviour.id;
    crate_record.components.push_back(std::move(behaviour));

    const std::array<Guid, 1> roots{crate};
    const EntityDocument fragment = extracted_nodes(document, roots);
    VOXEL_CHECK(fragment.entities.size() == 2);
    VOXEL_CHECK(!fragment.entities.front().parent.valid());

    EntityDocument target = document;
    const std::vector<Guid> copied =
        inserted_document(target, fragment, Guid{});
    VOXEL_CHECK(copied.size() == 1);
    VOXEL_CHECK(target.entities.size() == 4);
    VOXEL_CHECK(copied.front() != crate);

    const EntityRecord* copy = find_entity(target, copied.front());
    VOXEL_CHECK(copy != nullptr);
    const ComponentRecord* copied_behaviour =
        copy == nullptr ? nullptr : copy->find_component("game.door");
    VOXEL_CHECK(copied_behaviour != nullptr);
    if (copied_behaviour != nullptr) {
        VOXEL_CHECK(copied_behaviour->id != behaviour_id);
        const PropertyValue* panel = copied_behaviour->find("panel");
        VOXEL_CHECK(panel != nullptr);
        if (panel != nullptr) {
            VOXEL_CHECK(panel->entity.entity != flame);
            VOXEL_CHECK(has_node(target, panel->entity.entity));
            VOXEL_CHECK(
                is_ancestor(target, copied.front(), panel->entity.entity));
        }
    }

    const std::array<Guid, 1> removed{crate};
    const EntityDocument trimmed = removed_nodes(document, removed);
    VOXEL_CHECK(trimmed.entities.empty());

    std::vector<DocumentDiagnostic> problems =
        validate_document(document, fixture.registry);
    VOXEL_CHECK(!has_errors(problems));
    VOXEL_CHECK(
        std::ranges::any_of(problems, [](const DocumentDiagnostic& diagnostic) {
            return diagnostic.severity == DiagnosticSeverity::Warning;
        }));

    EntityDocument broken;
    EntityRecord lonely = make_entity("Body");
    lonely.components.push_back(fixture.body_component("static"));
    broken.entities.push_back(std::move(lonely));
    VOXEL_CHECK(has_errors(validate_document(broken, fixture.registry)));

    EntityDocument duplicated;
    EntityRecord one = make_entity("One");
    EntityRecord two = make_entity("Two");
    two.id = one.id;
    duplicated.entities.push_back(std::move(one));
    duplicated.entities.push_back(std::move(two));
    VOXEL_CHECK(has_errors(validate_document(duplicated, fixture.registry)));

    EntityRecord host = make_entity("Host");
    host.components.push_back(fixture.model_component());
    std::string reason;
    VOXEL_CHECK(!can_add_component(
        host, *fixture.registry.find(component_keys::voxel_model), reason));
    VOXEL_CHECK(!reason.empty());
    VOXEL_CHECK(can_add_component(
        host, *fixture.registry.find(component_keys::voxel_body), reason));

    EntityRecord bare = make_entity("Bare");
    const std::vector<std::string> missing = missing_requirements(
        bare, *fixture.registry.find(component_keys::voxel_body),
        fixture.registry);
    VOXEL_CHECK(missing.size() == 1);
    VOXEL_CHECK(missing.front() == component_keys::voxel_model);

    EntityRecord full = make_entity("Full");
    full.components.push_back(fixture.model_component());
    full.components.push_back(fixture.body_component("static"));
    const std::vector<std::string> dependents = component_dependents(
        full, component_keys::voxel_model, fixture.registry);
    VOXEL_CHECK(dependents.size() == 1);
    VOXEL_CHECK(dependents.front() == component_keys::voxel_body);

    EntityRecord lit = make_entity("Lit");
    lit.components.push_back(fixture.light_component());
    VOXEL_CHECK(!can_add_component(
        lit, *fixture.registry.find(component_keys::spot_light), reason));
}

void test_sibling_order() {
    EntityDocument document;
    EntityRecord first = make_entity("First");
    EntityRecord second = make_entity("Second");
    EntityRecord third = make_entity("Third");
    const Guid a = first.id;
    const Guid b = second.id;
    const Guid c = third.id;
    first.order = 0;
    second.order = 1;
    third.order = 2;
    document.entities.push_back(std::move(first));
    document.entities.push_back(std::move(second));
    document.entities.push_back(std::move(third));

    std::vector<NodeRef> roots = child_nodes(document, Guid{});
    VOXEL_CHECK(roots.size() == 3);
    VOXEL_CHECK(roots[0].id == a);
    VOXEL_CHECK(roots[2].id == c);
    VOXEL_CHECK(node_sibling_index(document, c) == 2);
    VOXEL_CHECK(sibling_count(document, Guid{}) == 3);

    // Moving the last node to the front renumbers the whole level.
    set_node_sibling_index(document, c, 0);
    roots = child_nodes(document, Guid{});
    VOXEL_CHECK(roots[0].id == c);
    VOXEL_CHECK(roots[1].id == a);
    VOXEL_CHECK(roots[2].id == b);
    VOXEL_CHECK(node_sibling_index(document, c) == 0);

    // A prefab instance can sort between two entities.
    PrefabInstanceRecord instance{};
    instance.id = generate_guid();
    instance.name = "Instance";
    instance.order = next_sibling_order(document, Guid{});
    const Guid placed = instance.id;
    document.instances.push_back(std::move(instance));
    set_node_sibling_index(document, placed, 1);
    roots = child_nodes(document, Guid{});
    VOXEL_CHECK(roots.size() == 4);
    VOXEL_CHECK(roots[1].id == placed);
    VOXEL_CHECK(roots[1].kind == NodeKind::Instance);
    VOXEL_CHECK(roots[2].id == a);

    // Reparenting appends, and an index places the node within the new parent.
    move_node(document, placed, a, 0, true);
    VOXEL_CHECK(node_parent(document, placed) == a);
    VOXEL_CHECK(child_nodes(document, a).size() == 1);
    VOXEL_CHECK(child_nodes(document, Guid{}).size() == 3);

    // A node can never be moved beneath its own descendant.
    move_node(document, a, placed, 0, true);
    VOXEL_CHECK(node_parent(document, a) == Guid{});

    // An out-of-range index clamps to the end rather than dropping the node.
    set_node_sibling_index(document, c, 99);
    VOXEL_CHECK(node_sibling_index(document, c) == 2);
}

} // namespace voxel::test
