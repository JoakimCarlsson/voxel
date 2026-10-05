#pragma once

#include <cstddef>
#include <cstdint>
#include <functional>
#include <memory>
#include <string>
#include <string_view>
#include <voxel/ui_node.hpp>
#include <voxel/ui_theme.hpp>

namespace voxel::ui::native {

/*
 * The boundary to the Rust control tree. Every control, interface and theme
 * lives in the Rust crate `voxel_ui` and is named by a nonzero integer; C++
 * keeps the public classes, which hold that integer, and the callbacks, which
 * Rust never calls. One entry, `voxel_ui_call`, takes an operation and a
 * request and fills a result; what happens to controls meanwhile waits as
 * notifications that `raise_notifications` takes and turns into callbacks once
 * the call has returned. The structs mirror those in
 * `engine/rust/voxel_native/src/ffi/ui.rs`, and `UiOp` mirrors its `OP_`
 * constants.
 */

/** The operations of `voxel_ui_call`, in the numbering of `ffi/ui.rs`. */
enum class UiOp : std::uint8_t {
#include "ui/ui_ops.inc"
};

/** @brief Returns the code the Rust side makes a kind of control by. */
[[nodiscard]] std::uint64_t node_kind_code(Kind kind) noexcept;

/** The kinds of notification, in the numbering of `NoteKind`. */
enum class NoteKind : std::uint8_t {
    Pressed,
    Toggled,
    ValueChanged,
    TextChanged,
    TextSubmitted,
    TabChanged,
    PopupClosed,
    ItemSelected,
    Resized,
    FocusEntered,
    FocusExited,
    MouseEntered,
    MouseExited,
    Destroyed
};

/** A style box as floats, as `StyleBoxC`. */
struct StyleBoxWire {
    std::uint64_t texture;
    float f[32];
};

/** One request, as `UiCallC`. */
struct CallWire {
    std::uint32_t op;
    std::uint32_t reserved;
    std::uint64_t id;
    std::uint64_t arg;
    std::uint64_t arg2;
    double v[8];
    const std::uint8_t* text;
    std::uint64_t text_length;
    const std::uint8_t* text2;
    std::uint64_t text2_length;
    StyleBoxWire* style;
    std::uint8_t* output;
    std::uint64_t output_capacity;
};

/** One answer, as `UiResultC`. */
struct ResultWire {
    double v[8];
    std::uint64_t id;
    std::uint64_t id2;
    std::uint64_t length;
    std::uint64_t pending;
};

/** One notification, as `UiNoteC`. */
struct NoteWire {
    std::uint64_t node;
    std::uint64_t index;
    double value;
    std::uint32_t kind;
    std::uint32_t text_length;
};

static_assert(sizeof(StyleBoxWire) == 136);
static_assert(sizeof(CallWire) == 152);
static_assert(sizeof(ResultWire) == 96);
static_assert(sizeof(NoteWire) == 32);

extern "C" {

/** Runs one operation; zero on success. */
std::int32_t voxel_ui_call(const CallWire* call, ResultWire* result);
/** Takes waiting notifications with their text appended to `text`; returns how
 * many were taken. */
std::uint64_t voxel_ui_take_notes(NoteWire* notes, std::uint64_t note_capacity,
                                  std::uint8_t* text,
                                  std::uint64_t text_capacity,
                                  std::uint64_t* remaining);
}

/** @brief Converts a style box to its wire form. */
[[nodiscard]] StyleBoxWire to_wire(const StyleBox& style) noexcept;
/** @brief Converts a style box from its wire form. */
[[nodiscard]] StyleBox from_wire(const StyleBoxWire& wire) noexcept;

/** @brief Builds one request, runs it and returns the answer, raising the
 * callbacks of what it caused. */
class Call {
  public:
    /** @brief Starts a request for an operation that names nothing. */
    explicit Call(UiOp op) noexcept;
    /** @brief Starts a request for an operation that changes a control,
     * interface or theme. */
    Call(UiOp op, std::uint64_t& id) noexcept;
    /** @brief Starts a request for an operation that reads a control, interface
     * or theme. */
    Call(UiOp op, const std::uint64_t& id) noexcept;

    /** @brief Sets the first integer argument. */
    Call& arg(std::uint64_t value) noexcept;
    /** @brief Sets the second integer argument. */
    Call& arg2(std::uint64_t value) noexcept;
    /** @brief Sets numeric argument `index`. */
    Call& v(std::size_t index, double value) noexcept;
    /** @brief Sets the first two numeric arguments to a vector. */
    Call& vec(Vec2 value) noexcept;
    /** @brief Sets the first four numeric arguments to a rectangle. */
    Call& rect(const Rect2& value) noexcept;
    /** @brief Sets the first four numeric arguments to a colour. */
    Call& color(Color4 value) noexcept;
    /** @brief Sets the text. */
    Call& text(std::string_view value) noexcept;
    /** @brief Sets the second text. */
    Call& text2(std::string_view value) noexcept;
    /** @brief Sets the style box to read or fill. */
    Call& style(StyleBoxWire& value) noexcept;
    /** @brief Sets where text is written. */
    Call& output(std::uint8_t* buffer, std::size_t capacity) noexcept;

    /** @brief Runs the request.
     * @throws std::runtime_error when the Rust side refuses it. */
    ResultWire run();
    /** @brief Runs the request and returns the text it wrote. */
    [[nodiscard]] std::string run_text();

  private:
    CallWire wire_{};
};

/** @brief Reads a numeric result as a vector. */
[[nodiscard]] inline Vec2 vec_of(const ResultWire& result,
                                 std::size_t first = 0) noexcept {
    return {static_cast<float>(result.v[first]),
            static_cast<float>(result.v[first + 1])};
}

/** @brief Reads four numeric results as a rectangle. */
[[nodiscard]] inline Rect2 rect_of(const ResultWire& result,
                                   std::size_t first = 0) noexcept {
    return {vec_of(result, first), vec_of(result, first + 2)};
}

/** @brief Reads four numeric results as a colour. */
[[nodiscard]] inline Color4 color_of(const ResultWire& result,
                                     std::size_t first = 0) noexcept {
    return {static_cast<float>(result.v[first]),
            static_cast<float>(result.v[first + 1]),
            static_cast<float>(result.v[first + 2]),
            static_cast<float>(result.v[first + 3])};
}

/** @brief Reads a numeric result as a flag. */
[[nodiscard]] inline bool flag_of(const ResultWire& result,
                                  std::size_t index = 0) noexcept {
    return result.v[index] != 0.0;
}

/** @brief Takes the notifications that wait and raises each as the callback of
 * the control it happened to, until none wait. A call from inside a callback
 * returns at once, because the outer call goes on taking them in order. */
void raise_notifications();

/** What the C++ side keeps for one control: its callbacks and the theme it
 * keeps alive. */
struct NodeData {
    std::function<void()> pressed;
    std::function<void(bool)> toggled;
    std::function<void(double)> value_changed;
    std::function<void(const std::string&)> text_changed;
    std::function<void(const std::string&)> text_submitted;
    std::function<void(std::size_t)> tab_changed;
    std::function<void()> closed;
    std::function<void(std::size_t)> item_selected;
    std::function<void()> resized;
    std::function<void()> focus_entered;
    std::function<void()> focus_exited;
    std::function<void()> mouse_entered;
    std::function<void()> mouse_exited;
    std::shared_ptr<Theme> theme;
};

/** @brief Returns what is kept for a control, made when absent. */
[[nodiscard]] NodeData& node_data(std::uint64_t node);

} // namespace voxel::ui::native
