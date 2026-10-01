#include <algorithm>
#include <string>
#include <unordered_map>
#include <utility>
#include <vector>
#include <voxel/component_adapter.hpp>
#include <voxel/component_type.hpp>

namespace voxel {
namespace {

/** A registered component type with its optional adapter and behaviour factory.
 */
struct Entry {
    ComponentTypeDescriptor type;
    std::unique_ptr<ComponentAdapter> adapter;
    BehaviorFactory factory;
};

} // namespace

const PropertyDescriptor*
ComponentTypeDescriptor::find_property(std::string_view key) const noexcept {
    for (const PropertyDescriptor& property : properties) {
        if (property.key == key) {
            return &property;
        }
    }
    return nullptr;
}

/** Storage for the registered entries and the descriptor list exposed by
 * types(). */
struct ComponentRegistry::Impl {
    std::vector<Entry> entries;
    std::vector<ComponentTypeDescriptor> descriptors;

    /** @brief Rebuilds the descriptor list from the entries. */
    void refresh() {
        descriptors.clear();
        descriptors.reserve(entries.size());
        for (const Entry& entry : entries) {
            descriptors.push_back(entry.type);
        }
    }

    /**
     * @brief Finds an entry by component key.
     * @param key Component type key.
     * @return The entry, or nullptr when not registered.
     */
    [[nodiscard]] Entry* find(std::string_view key) noexcept {
        for (Entry& entry : entries) {
            if (entry.type.key == key) {
                return &entry;
            }
        }
        return nullptr;
    }

    /**
     * @brief Finds an entry by component key.
     * @param key Component type key.
     * @return The entry, or nullptr when not registered.
     */
    [[nodiscard]] const Entry* find(std::string_view key) const noexcept {
        for (const Entry& entry : entries) {
            if (entry.type.key == key) {
                return &entry;
            }
        }
        return nullptr;
    }

    /**
     * @brief Registers a type or replaces the descriptor of an existing one.
     * @param type Descriptor to store.
     * @param adapter Adapter to keep; a null adapter leaves an existing one
     * unchanged.
     * @param factory Behaviour factory to keep; an empty one leaves an existing
     * one unchanged.
     */
    void install(ComponentTypeDescriptor type,
                 std::unique_ptr<ComponentAdapter> adapter,
                 BehaviorFactory factory) {
        if (Entry* existing = find(type.key)) {
            existing->type = std::move(type);
            if (adapter != nullptr) {
                existing->adapter = std::move(adapter);
            }
            if (factory) {
                existing->factory = std::move(factory);
            }
        } else {
            entries.push_back(
                Entry{std::move(type), std::move(adapter), std::move(factory)});
        }
        refresh();
    }
};

ComponentRegistry::ComponentRegistry() : impl_{std::make_unique<Impl>()} {}

ComponentRegistry::~ComponentRegistry() = default;

ComponentRegistry::ComponentRegistry(ComponentRegistry&&) noexcept = default;

ComponentRegistry&
ComponentRegistry::operator=(ComponentRegistry&&) noexcept = default;

void ComponentRegistry::add(ComponentTypeDescriptor type) {
    impl_->install(std::move(type), nullptr, {});
}

void ComponentRegistry::add(ComponentTypeDescriptor type,
                            std::unique_ptr<ComponentAdapter> adapter) {
    impl_->install(std::move(type), std::move(adapter), {});
}

void ComponentRegistry::add_behavior(ComponentTypeDescriptor type,
                                     BehaviorFactory factory) {
    type.source = ComponentSource::Game;
    impl_->install(std::move(type), nullptr, std::move(factory));
}

const ComponentTypeDescriptor*
ComponentRegistry::find(std::string_view key) const noexcept {
    const Entry* entry = impl_->find(key);
    return entry == nullptr ? nullptr : &entry->type;
}

const ComponentAdapter*
ComponentRegistry::adapter(std::string_view key) const noexcept {
    const Entry* entry = impl_->find(key);
    return entry == nullptr ? nullptr : entry->adapter.get();
}

const BehaviorFactory*
ComponentRegistry::behavior_factory(std::string_view key) const noexcept {
    const Entry* entry = impl_->find(key);
    if (entry == nullptr || !entry->factory) {
        return nullptr;
    }
    return &entry->factory;
}

std::span<const ComponentTypeDescriptor>
ComponentRegistry::types() const noexcept {
    return impl_->descriptors;
}

void ComponentRegistry::remove_source(ComponentSource source) {
    std::erase_if(impl_->entries, [source](const Entry& entry) {
        return entry.type.source == source;
    });
    impl_->refresh();
}

std::string ComponentRegistry::fingerprint() const {
    std::vector<std::string> lines;
    lines.reserve(impl_->entries.size());
    for (const Entry& entry : impl_->entries) {
        std::string line = entry.type.key + ":" +
                           std::to_string(entry.type.schema_version) + ":" +
                           (entry.type.allow_multiple ? "m" : "s");
        for (const PropertyDescriptor& property : entry.type.properties) {
            line += "|" + property.key + "=" +
                    std::string{property_type_key(property.type)};
            for (const PropertyEnumOption& option : property.options) {
                line += "," + option.key;
            }
        }
        lines.push_back(std::move(line));
    }
    std::ranges::sort(lines);
    std::uint64_t hash = 1469598103934665603ULL;
    for (const std::string& line : lines) {
        for (const char character : line) {
            hash ^= static_cast<std::uint64_t>(
                static_cast<unsigned char>(character));
            hash *= 1099511628211ULL;
        }
        hash ^= '\n';
        hash *= 1099511628211ULL;
    }
    std::string text;
    for (int shift = 60; shift >= 0; shift -= 4) {
        text.push_back("0123456789abcdef"[(hash >> shift) & 0xFULL]);
    }
    return text;
}

bool is_ui_component(const ComponentRegistry& registry,
                     std::string_view type) noexcept {
    const ComponentTypeDescriptor* descriptor = registry.find(type);
    return descriptor != nullptr &&
           descriptor->category == component_categories::user_interface;
}

bool is_ui_container(std::string_view type) noexcept {
    return type == component_keys::ui_box_container ||
           type == component_keys::ui_margin_container ||
           type == component_keys::ui_center_container ||
           type == component_keys::ui_grid_container ||
           type == component_keys::ui_panel_container ||
           type == component_keys::ui_scroll_container ||
           type == component_keys::ui_tab_container;
}

ComponentRegistry& component_registry() {
    static ComponentRegistry registry = [] {
        ComponentRegistry created;
        register_builtin_component_types(created);
        return created;
    }();
    return registry;
}

} // namespace voxel
