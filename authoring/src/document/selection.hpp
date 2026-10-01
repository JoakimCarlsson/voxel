#pragma once

#include <cstddef>
#include <span>
#include <vector>
#include <voxel/entity_document.hpp>

namespace voxel::authoring {

/** @brief An ordered set of selected document nodes with one primary node, the
 * most recently selected. */
class Selection final {
  public:
    /** @brief Deselects every node. */
    void clear() noexcept;
    /**
     * @brief Replaces the selection with a single node; an invalid Guid leaves
     * it empty.
     * @param node Node to select.
     */
    void set(Guid node);
    /**
     * @brief Adds a node and makes it primary; an already selected node only
     * becomes primary.
     * @param node Node to add.
     */
    void add(Guid node);
    /**
     * @brief Removes a node; the last remaining node becomes primary.
     * @param node Node to remove.
     */
    void remove(Guid node);
    /**
     * @brief Removes the node when selected, otherwise adds it.
     * @param node Node to toggle.
     */
    void toggle(Guid node);

    /**
     * @brief Tells whether the node is selected.
     * @param node Node to look for.
     */
    [[nodiscard]] bool contains(Guid node) const noexcept;
    /** @brief Tells whether nothing is selected. */
    [[nodiscard]] bool empty() const noexcept;
    /** @brief Returns the primary node, or an invalid Guid when nothing is
     * selected. */
    [[nodiscard]] Guid primary() const noexcept;
    /** @brief Returns the selected nodes in selection order. */
    [[nodiscard]] std::span<const Guid> nodes() const noexcept;

    /**
     * @brief Drops nodes that no longer exist in the document and repairs the
     * primary node.
     * @param document Document the nodes must belong to.
     */
    void retain_valid(const EntityDocument& document);

  private:
    std::vector<Guid> nodes_;
    Guid primary_{};
};

} // namespace voxel::authoring
