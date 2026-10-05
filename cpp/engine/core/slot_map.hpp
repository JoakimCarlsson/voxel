#pragma once

#include <cstddef>
#include <cstdint>
#include <optional>
#include <span>
#include <stdexcept>
#include <utility>
#include <vector>
#include <voxel/handle.hpp>

namespace voxel {

/** Generational storage that hands out stable handles and iterates in
 * insertion-swap order. */
template <class T, class Tag> class SlotMap final {
  public:
    using HandleType = Handle<Tag>;

    /**
     * @brief Constructs a value in a free or new slot.
     * @param args Constructor arguments.
     * @return Handle to the new value.
     */
    template <class... Args> HandleType emplace(Args&&... args) {
        std::uint32_t index{};
        if (free_.empty()) {
            index = static_cast<std::uint32_t>(slots_.size());
            slots_.emplace_back();
        } else {
            index = free_.back();
            free_.pop_back();
        }
        Slot& slot = slots_[index];
        slot.value.emplace(std::forward<Args>(args)...);
        const HandleType handle{index, slot.generation};
        live_.push_back(handle);
        return handle;
    }

    /**
     * @brief Tests whether a handle refers to a live value.
     * @param handle Handle to test.
     * @return True when the slot is occupied with the same generation.
     */
    [[nodiscard]] bool contains(HandleType handle) const noexcept {
        return handle.index < slots_.size() &&
               slots_[handle.index].generation == handle.generation &&
               slots_[handle.index].value.has_value();
    }

    /**
     * @brief Looks up a value.
     * @param handle Handle to resolve.
     * @return Pointer to the value, or null when the handle is stale.
     */
    [[nodiscard]] T* find(HandleType handle) noexcept {
        if (!contains(handle)) {
            return nullptr;
        }
        std::optional<T>& value = slots_[handle.index].value;
        if (!value.has_value()) {
            return nullptr;
        }
        return &*value;
    }

    /**
     * @brief Looks up a value.
     * @param handle Handle to resolve.
     * @return Pointer to the value, or null when the handle is stale.
     */
    [[nodiscard]] const T* find(HandleType handle) const noexcept {
        if (!contains(handle)) {
            return nullptr;
        }
        const std::optional<T>& value = slots_[handle.index].value;
        if (!value.has_value()) {
            return nullptr;
        }
        return &*value;
    }

    /**
     * @brief Looks up a value that must exist.
     * @param handle Handle to resolve.
     * @return Reference to the value.
     * @throws std::out_of_range When the handle is stale.
     */
    [[nodiscard]] T& at(HandleType handle) {
        T* value = find(handle);
        if (value == nullptr) {
            throw std::out_of_range{"Handle does not refer to a live object"};
        }
        return *value;
    }

    /**
     * @brief Looks up a value that must exist.
     * @param handle Handle to resolve.
     * @return Reference to the value.
     * @throws std::out_of_range When the handle is stale.
     */
    [[nodiscard]] const T& at(HandleType handle) const {
        const T* value = find(handle);
        if (value == nullptr) {
            throw std::out_of_range{"Handle does not refer to a live object"};
        }
        return *value;
    }

    /**
     * @brief Destroys a value and invalidates its handle.
     * @param handle Handle to erase.
     * @throws std::out_of_range When the handle is stale.
     *
     * The last live handle takes the erased handle's position in handles().
     */
    void erase(HandleType handle) {
        if (!contains(handle)) {
            throw std::out_of_range{"Handle does not refer to a live object"};
        }
        Slot& slot = slots_[handle.index];
        slot.value.reset();
        ++slot.generation;
        free_.push_back(handle.index);
        for (std::size_t i = 0; i < live_.size(); ++i) {
            if (live_[i] == handle) {
                live_[i] = live_.back();
                live_.pop_back();
                break;
            }
        }
    }

    /**
     * @brief Counts live values.
     * @return Number of live handles.
     */
    [[nodiscard]] std::size_t size() const noexcept {
        return live_.size();
    }

    /**
     * @brief Lists live handles.
     * @return View of the live handles, invalidated by emplace and erase.
     */
    [[nodiscard]] std::span<const HandleType> handles() const noexcept {
        return live_;
    }

  private:
    /** A value cell with the generation that guards its handles. */
    struct Slot {
        std::optional<T> value;
        std::uint32_t generation{1};
    };

    std::vector<Slot> slots_;
    std::vector<std::uint32_t> free_;
    std::vector<HandleType> live_;
};

} // namespace voxel
