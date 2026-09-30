#include "physics/constraint_graph.hpp"

#include "physics/contact.hpp"

namespace voxel {

void ConstraintGraph::reserve_bodies(std::size_t body_count) {
    const std::size_t words = (body_count + 63U) / 64U;
    if (words <= words_) {
        return;
    }
    words_ = words;
    for (std::uint32_t color = 0; color < overflow_color; ++color) {
        colors_[color].bodies.resize(words_, 0U);
    }
}

bool ConstraintGraph::is_free(const Color& color,
                              std::uint32_t body) const noexcept {
    return (color.bodies[body / 64U] & (std::uint64_t{1} << (body % 64U))) ==
           0U;
}

void ConstraintGraph::take(Color& color, std::uint32_t body) noexcept {
    color.bodies[body / 64U] |= std::uint64_t{1} << (body % 64U);
}

void ConstraintGraph::release(Color& color, std::uint32_t body) noexcept {
    color.bodies[body / 64U] &= ~(std::uint64_t{1} << (body % 64U));
}

GraphSlot ConstraintGraph::add(std::uint32_t contact,
                               const GraphBodies& bodies) {
    std::uint32_t chosen = overflow_color;
    if (bodies.b_is_static) {
        for (std::uint32_t color = overflow_color - 1; color >= 1; --color) {
            if (is_free(colors_[color], bodies.a)) {
                take(colors_[color], bodies.a);
                chosen = color;
                break;
            }
        }
    } else {
        for (std::uint32_t color = 0; color < dynamic_color_count; ++color) {
            if (is_free(colors_[color], bodies.a) &&
                is_free(colors_[color], bodies.b)) {
                take(colors_[color], bodies.a);
                take(colors_[color], bodies.b);
                chosen = color;
                break;
            }
        }
    }
    Color& target = colors_[chosen];
    const auto local = static_cast<std::uint32_t>(target.contacts.size());
    target.contacts.push_back(contact);
    ++size_;
    return {chosen, local};
}

std::uint32_t ConstraintGraph::remove(const GraphSlot& slot,
                                      const GraphBodies& bodies) {
    Color& target = colors_[slot.color];
    if (slot.color != overflow_color) {
        release(target, bodies.a);
        if (!bodies.b_is_static) {
            release(target, bodies.b);
        }
    }
    const std::uint32_t last = target.contacts.back();
    std::uint32_t moved = null_link;
    if (slot.local + 1U != target.contacts.size()) {
        target.contacts[slot.local] = last;
        moved = last;
    }
    target.contacts.pop_back();
    --size_;
    return moved;
}

std::uint32_t ConstraintGraph::used_colors() const noexcept {
    std::uint32_t used = 0;
    for (std::uint32_t color = 0; color < overflow_color; ++color) {
        if (!colors_[color].contacts.empty()) {
            used = color + 1U;
        }
    }
    return used;
}

} // namespace voxel
