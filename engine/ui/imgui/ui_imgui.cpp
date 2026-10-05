#include "ui/imgui/ui_imgui.hpp"

#include "platform/window/imgui_events_window.hpp"
#include "renderer/renderer.hpp"
#include "ui/imgui/imgui_bridge.hpp"

#ifdef VOXEL_IMGUI

#include <cfloat>
#include <imgui.h>
#include <stdexcept>
#include <string>
#include <voxel/desktop.hpp>

namespace voxel {

/** The platform state Dear ImGui's callbacks reach through its user data. */
struct UiImguiPlatform {
    const Window* window{};
    std::string clipboard;
    bool text_input{};
};

namespace {

/** @brief Returns the platform state of the current context. */
[[nodiscard]] UiImguiPlatform& platform_state() {
    return *static_cast<UiImguiPlatform*>(
        ImGui::GetIO().BackendPlatformUserData);
}

/** @brief Maps a letter or digit a key types to its Dear ImGui key, or
 * ImGuiKey_None. */
[[nodiscard]] ImGuiKey key_from_character(std::uint32_t character) noexcept {
    if (character >= 'a' && character <= 'z') {
        return static_cast<ImGuiKey>(ImGuiKey_A + (character - 'a'));
    }
    if (character >= 'A' && character <= 'Z') {
        return static_cast<ImGuiKey>(ImGuiKey_A + (character - 'A'));
    }
    return ImGuiKey_None;
}

/** @brief Maps a physical key to its Dear ImGui key, or ImGuiKey_None. */
[[nodiscard]] ImGuiKey key_from_physical(PhysicalKey key) noexcept {
    const auto code = static_cast<std::uint8_t>(key);
    const auto offset = [code](PhysicalKey first, ImGuiKey base) {
        return static_cast<ImGuiKey>(base +
                                     (code - static_cast<std::uint8_t>(first)));
    };
    if (key >= PhysicalKey::a && key <= PhysicalKey::z) {
        return offset(PhysicalKey::a, ImGuiKey_A);
    }
    if (key >= PhysicalKey::digit_0 && key <= PhysicalKey::digit_9) {
        return offset(PhysicalKey::digit_0, ImGuiKey_0);
    }
    if (key >= PhysicalKey::f1 && key <= PhysicalKey::f12) {
        return offset(PhysicalKey::f1, ImGuiKey_F1);
    }
    if (key >= PhysicalKey::keypad_0 && key <= PhysicalKey::keypad_9) {
        return offset(PhysicalKey::keypad_0, ImGuiKey_Keypad0);
    }
    switch (key) {
    case PhysicalKey::escape:
        return ImGuiKey_Escape;
    case PhysicalKey::enter:
        return ImGuiKey_Enter;
    case PhysicalKey::tab:
        return ImGuiKey_Tab;
    case PhysicalKey::space:
        return ImGuiKey_Space;
    case PhysicalKey::backspace:
        return ImGuiKey_Backspace;
    case PhysicalKey::insert:
        return ImGuiKey_Insert;
    case PhysicalKey::delete_key:
        return ImGuiKey_Delete;
    case PhysicalKey::home:
        return ImGuiKey_Home;
    case PhysicalKey::end:
        return ImGuiKey_End;
    case PhysicalKey::page_up:
        return ImGuiKey_PageUp;
    case PhysicalKey::page_down:
        return ImGuiKey_PageDown;
    case PhysicalKey::left:
        return ImGuiKey_LeftArrow;
    case PhysicalKey::right:
        return ImGuiKey_RightArrow;
    case PhysicalKey::up:
        return ImGuiKey_UpArrow;
    case PhysicalKey::down:
        return ImGuiKey_DownArrow;
    case PhysicalKey::left_shift:
        return ImGuiKey_LeftShift;
    case PhysicalKey::right_shift:
        return ImGuiKey_RightShift;
    case PhysicalKey::left_control:
        return ImGuiKey_LeftCtrl;
    case PhysicalKey::right_control:
        return ImGuiKey_RightCtrl;
    case PhysicalKey::left_alt:
        return ImGuiKey_LeftAlt;
    case PhysicalKey::right_alt:
        return ImGuiKey_RightAlt;
    case PhysicalKey::left_super:
        return ImGuiKey_LeftSuper;
    case PhysicalKey::right_super:
        return ImGuiKey_RightSuper;
    case PhysicalKey::caps_lock:
        return ImGuiKey_CapsLock;
    case PhysicalKey::scroll_lock:
        return ImGuiKey_ScrollLock;
    case PhysicalKey::num_lock:
        return ImGuiKey_NumLock;
    case PhysicalKey::print_screen:
        return ImGuiKey_PrintScreen;
    case PhysicalKey::pause:
        return ImGuiKey_Pause;
    case PhysicalKey::menu:
        return ImGuiKey_Menu;
    case PhysicalKey::minus:
        return ImGuiKey_Minus;
    case PhysicalKey::equal:
        return ImGuiKey_Equal;
    case PhysicalKey::left_bracket:
        return ImGuiKey_LeftBracket;
    case PhysicalKey::right_bracket:
        return ImGuiKey_RightBracket;
    case PhysicalKey::backslash:
        return ImGuiKey_Backslash;
    case PhysicalKey::semicolon:
        return ImGuiKey_Semicolon;
    case PhysicalKey::apostrophe:
        return ImGuiKey_Apostrophe;
    case PhysicalKey::grave_accent:
        return ImGuiKey_GraveAccent;
    case PhysicalKey::comma:
        return ImGuiKey_Comma;
    case PhysicalKey::period:
        return ImGuiKey_Period;
    case PhysicalKey::slash:
        return ImGuiKey_Slash;
    case PhysicalKey::keypad_decimal:
        return ImGuiKey_KeypadDecimal;
    case PhysicalKey::keypad_divide:
        return ImGuiKey_KeypadDivide;
    case PhysicalKey::keypad_multiply:
        return ImGuiKey_KeypadMultiply;
    case PhysicalKey::keypad_subtract:
        return ImGuiKey_KeypadSubtract;
    case PhysicalKey::keypad_add:
        return ImGuiKey_KeypadAdd;
    case PhysicalKey::keypad_enter:
        return ImGuiKey_KeypadEnter;
    case PhysicalKey::keypad_equal:
        return ImGuiKey_KeypadEqual;
    default:
        return ImGuiKey_None;
    }
}

/** @brief Maps a Dear ImGui cursor to the engine's cursor shape. */
[[nodiscard]] CursorShape cursor_shape(ImGuiMouseCursor cursor) noexcept {
    switch (cursor) {
    case ImGuiMouseCursor_TextInput:
        return CursorShape::TextInput;
    case ImGuiMouseCursor_ResizeAll:
        return CursorShape::ResizeAll;
    case ImGuiMouseCursor_ResizeNS:
        return CursorShape::ResizeVertical;
    case ImGuiMouseCursor_ResizeEW:
        return CursorShape::ResizeHorizontal;
    case ImGuiMouseCursor_ResizeNESW:
        return CursorShape::ResizeDiagonalUp;
    case ImGuiMouseCursor_ResizeNWSE:
        return CursorShape::ResizeDiagonalDown;
    case ImGuiMouseCursor_Hand:
        return CursorShape::Hand;
    case ImGuiMouseCursor_NotAllowed:
        return CursorShape::NotAllowed;
    default:
        return CursorShape::Arrow;
    }
}

/** @brief Maps an engine mouse button to Dear ImGui's button index. */
[[nodiscard]] int mouse_index(MouseButton button) noexcept {
    switch (button) {
    case MouseButton::left:
        return ImGuiMouseButton_Left;
    case MouseButton::right:
        return ImGuiMouseButton_Right;
    case MouseButton::middle:
        return ImGuiMouseButton_Middle;
    case MouseButton::side_back:
        return 3;
    case MouseButton::side_forward:
        return 4;
    default:
        return -1;
    }
}

/** @brief Reads the clipboard for Dear ImGui; the text lives until the next
 * read. */
const char* get_clipboard(ImGuiContext* /*context*/) {
    UiImguiPlatform& state = platform_state();
    state.clipboard = clipboard_text();
    return state.clipboard.c_str();
}

/** @brief Writes the clipboard for Dear ImGui. */
void set_clipboard(ImGuiContext* /*context*/, const char* text) {
    static_cast<void>(set_clipboard_text(text != nullptr ? text : ""));
}

/** @brief Records whether a widget wants text and places the input method's
 * window at its cursor. */
void set_ime_data(ImGuiContext* /*context*/, ImGuiViewport* /*viewport*/,
                  ImGuiPlatformImeData* data) {
    UiImguiPlatform& state = platform_state();
    state.text_input = data->WantVisible || data->WantTextInput;
    if (data->WantVisible && state.window != nullptr) {
        state.window->set_text_input_area(
            Vec2{data->InputPos.x, data->InputPos.y},
            Vec2{1.0F, data->InputLineHeight});
    }
}

/** Feeds window events into ImGuiIO. */
class ImguiSink final : public PlatformEventSink {
  public:
    /** @brief Creates a sink over the current context's IO. */
    explicit ImguiSink(ImGuiIO& io) : io_{&io} {}

    /** @brief Reports the held modifiers as Dear ImGui's modifier keys. */
    void modifiers(std::uint32_t bits) override {
        io_->AddKeyEvent(ImGuiMod_Ctrl, (bits & modifier_control) != 0);
        io_->AddKeyEvent(ImGuiMod_Shift, (bits & modifier_shift) != 0);
        io_->AddKeyEvent(ImGuiMod_Alt, (bits & modifier_alt) != 0);
        io_->AddKeyEvent(ImGuiMod_Super, (bits & modifier_super) != 0);
    }
    /** @brief Reports a key, by the letter it types when it types one. */
    void key(PhysicalKey key, std::uint32_t character, bool pressed) override {
        ImGuiKey mapped = key_from_character(character);
        if (mapped == ImGuiKey_None) {
            mapped = key_from_physical(key);
        }
        if (mapped != ImGuiKey_None) {
            io_->AddKeyEvent(mapped, pressed);
        }
    }
    /** @brief Reports typed text. */
    void text(std::string_view utf8) override {
        const std::string terminated{utf8};
        io_->AddInputCharactersUTF8(terminated.c_str());
    }
    /** @brief Reports the pointer position. */
    void mouse_position(Vec2 position) override {
        io_->AddMousePosEvent(position.x, position.y);
    }
    /** @brief Reports that the pointer left the window. */
    void pointer_left() override {
        io_->AddMousePosEvent(-FLT_MAX, -FLT_MAX);
    }
    /** @brief Reports a mouse button. */
    void mouse_button(MouseButton button, bool pressed) override {
        const int index = mouse_index(button);
        if (index >= 0) {
            io_->AddMouseButtonEvent(index, pressed);
        }
    }
    /** @brief Reports a wheel scroll in lines. */
    void mouse_wheel(Vec2 delta) override {
        io_->AddMouseWheelEvent(delta.x, delta.y);
    }
    /** @brief Reports a focus change. */
    void focus(bool focused) override {
        io_->AddFocusEvent(focused);
    }

  private:
    ImGuiIO* io_;
};

} // namespace

UiImgui::UiImgui(const Window& window, Renderer& renderer)
    : window_{&window}, renderer_{&renderer},
      last_frame_{std::chrono::steady_clock::now()},
      platform_{std::make_unique<UiImguiPlatform>(
          UiImguiPlatform{&window, {}, false})} {
    IMGUI_CHECKVERSION();
    if (ImGui::CreateContext() == nullptr) {
        throw std::runtime_error{"Could not create the Dear ImGui context"};
    }
    ImGuiIO& io = ImGui::GetIO();
    io.IniFilename = nullptr;
    io.ConfigFlags |= ImGuiConfigFlags_NavEnableKeyboard;
    io.BackendPlatformName = "voxel_window";
    io.BackendRendererName = "voxel_render";
    io.BackendFlags |= ImGuiBackendFlags_HasMouseCursors;
    io.BackendPlatformUserData = platform_.get();
    ImGuiPlatformIO& platform = ImGui::GetPlatformIO();
    platform.Platform_GetClipboardTextFn = get_clipboard;
    platform.Platform_SetClipboardTextFn = set_clipboard;
    platform.Platform_SetImeDataFn = set_ime_data;
    ImGui::StyleColorsDark();
    imgui_bridge_init();
}

UiImgui::~UiImgui() {
    imgui_bridge_shutdown(renderer_->token());
    ImGui::GetIO().BackendPlatformUserData = nullptr;
    ImGui::DestroyContext();
}

void UiImgui::process_event(const WindowEvent& event) {
    ImguiSink sink{ImGui::GetIO()};
    dispatch_platform_event(event, sink);
}

bool UiImgui::wants_mouse() const noexcept {
    return ImGui::GetIO().WantCaptureMouse;
}

bool UiImgui::wants_keyboard() const noexcept {
    return ImGui::GetIO().WantCaptureKeyboard;
}

bool UiImgui::wants_text_input() const noexcept {
    return platform_->text_input;
}

void UiImgui::begin_frame() {
    ImGuiIO& io = ImGui::GetIO();
    WindowMetrics metrics;
    if (window_->metrics(metrics) && metrics.width > 0 && metrics.height > 0) {
        io.DisplaySize = ImVec2{static_cast<float>(metrics.width),
                                static_cast<float>(metrics.height)};
        io.DisplayFramebufferScale =
            ImVec2{static_cast<float>(metrics.pixel_width) /
                       static_cast<float>(metrics.width),
                   static_cast<float>(metrics.pixel_height) /
                       static_cast<float>(metrics.height)};
    }
    const std::chrono::steady_clock::time_point now =
        std::chrono::steady_clock::now();
    const float delta = std::chrono::duration<float>(now - last_frame_).count();
    io.DeltaTime = delta > 0.0F ? delta : 1.0F / 60.0F;
    last_frame_ = now;
    if ((io.ConfigFlags & ImGuiConfigFlags_NoMouseCursorChange) == 0) {
        const ImGuiMouseCursor cursor = ImGui::GetMouseCursor();
        if (cursor != cursor_) {
            cursor_ = cursor;
            set_cursor_shape(cursor_shape(cursor));
        }
    }
    ImGui::NewFrame();
}

void UiImgui::end_frame() const {
    ImGui::Render();
}

void UiImgui::submit(std::uint32_t width, std::uint32_t height) const {
    static_cast<void>(imgui_submit_draw_data(
        renderer_->token(), ImGui::GetDrawData(), width, height));
}

} // namespace voxel

#else

namespace voxel {

struct UiImguiPlatform {};

UiImgui::UiImgui(const Window& window, Renderer& renderer)
    : window_{&window}, renderer_{&renderer} {}
UiImgui::~UiImgui() = default;
void UiImgui::process_event(const WindowEvent&) {}
bool UiImgui::wants_mouse() const noexcept {
    return false;
}
bool UiImgui::wants_keyboard() const noexcept {
    return false;
}
bool UiImgui::wants_text_input() const noexcept {
    return false;
}
void UiImgui::begin_frame() {}
void UiImgui::end_frame() const {}
void UiImgui::submit(std::uint32_t, std::uint32_t) const {}

} // namespace voxel

#endif
