#include "ui/imgui/imgui_bridge.hpp"

#ifdef VOXEL_IMGUI

#include <imgui.h>
#include <vector>

namespace voxel {
namespace {

static_assert(sizeof(ImDrawVert) == 20);
static_assert(offsetof(ImDrawVert, pos) == 0);
static_assert(offsetof(ImDrawVert, uv) == 8);
static_assert(offsetof(ImDrawVert, col) == 16);
static_assert(sizeof(ImDrawIdx) == 2 || sizeof(ImDrawIdx) == 4);

/** @brief Returns the wire code of a texture format: 0 RGBA32, 1 Alpha8. */
[[nodiscard]] std::uint32_t wire_format(ImTextureFormat format) noexcept {
    return format == ImTextureFormat_Alpha8 ? 1U : 0U;
}

/** @brief Creates the texture a WantCreate request describes and records its
 * id; returns false when the renderer refused it. */
[[nodiscard]] bool create_texture(std::uint64_t renderer, ImTextureData& tex) {
    std::uint64_t id = 0;
    const std::int32_t status = voxel_imgui_create_texture(
        renderer, static_cast<std::uint32_t>(tex.Width),
        static_cast<std::uint32_t>(tex.Height), wire_format(tex.Format),
        static_cast<const std::uint8_t*>(tex.GetPixels()),
        static_cast<std::uint64_t>(tex.GetSizeInBytes()), &id);
    if (status != 0 || id == 0) {
        return false;
    }
    tex.SetTexID(static_cast<ImTextureID>(id));
    tex.SetStatus(ImTextureStatus_OK);
    return true;
}

/** @brief Writes the box a WantUpdates request changed; returns false when the
 * renderer refused it. */
[[nodiscard]] bool update_texture(std::uint64_t renderer, ImTextureData& tex) {
    const ImTextureRect& box = tex.UpdateRect;
    const std::int32_t status = voxel_imgui_update_texture(
        renderer, static_cast<std::uint64_t>(tex.GetTexID()),
        wire_format(tex.Format), box.x, box.y, box.w, box.h,
        static_cast<const std::uint8_t*>(tex.GetPixels()),
        static_cast<std::uint64_t>(tex.GetSizeInBytes()));
    if (status != 0) {
        return false;
    }
    tex.SetStatus(ImTextureStatus_OK);
    return true;
}

/** @brief Releases the texture a WantDestroy request names. */
void destroy_texture(std::uint64_t renderer, ImTextureData& tex) {
    static_cast<void>(voxel_imgui_destroy_texture(
        renderer, static_cast<std::uint64_t>(tex.GetTexID())));
    tex.SetTexID(ImTextureID_Invalid);
    tex.SetStatus(ImTextureStatus_Destroyed);
}

/** @brief Services one texture request; returns false when it failed. */
[[nodiscard]] bool service_texture(std::uint64_t renderer, ImTextureData& tex) {
    switch (tex.Status) {
    case ImTextureStatus_WantCreate:
        return create_texture(renderer, tex);
    case ImTextureStatus_WantUpdates:
        return update_texture(renderer, tex);
    case ImTextureStatus_WantDestroy:
        destroy_texture(renderer, tex);
        return true;
    default:
        return true;
    }
}

} // namespace

void imgui_bridge_init() {
    ImGuiIO& io = ImGui::GetIO();
    io.BackendFlags |= ImGuiBackendFlags_RendererHasTextures;
    io.BackendFlags |= ImGuiBackendFlags_RendererHasVtxOffset;
}

bool imgui_submit_draw_data(std::uint64_t renderer, ImDrawData* data,
                            std::uint32_t width, std::uint32_t height) {
    if (data == nullptr) {
        return true;
    }
    bool serviced = true;
    if (data->Textures != nullptr) {
        for (ImTextureData* tex : *data->Textures) {
            serviced = service_texture(renderer, *tex) && serviced;
        }
    }
    if (!data->Valid || data->CmdLists.Size == 0 ||
        data->DisplaySize.x <= 0.0F || data->DisplaySize.y <= 0.0F) {
        return serviced;
    }

    std::size_t command_total = 0;
    for (const ImDrawList* list : data->CmdLists) {
        command_total += static_cast<std::size_t>(list->CmdBuffer.Size);
    }
    std::vector<ImguiWireCommand> commands;
    commands.reserve(command_total);
    std::vector<ImguiWireList> lists;
    lists.reserve(static_cast<std::size_t>(data->CmdLists.Size));
    std::vector<std::size_t> first_command;
    first_command.reserve(lists.capacity());
    for (const ImDrawList* list : data->CmdLists) {
        first_command.push_back(commands.size());
        for (const ImDrawCmd& cmd : list->CmdBuffer) {
            if (cmd.UserCallback != nullptr || cmd.ElemCount == 0) {
                continue;
            }
            commands.push_back(
                ImguiWireCommand{{cmd.ClipRect.x, cmd.ClipRect.y,
                                  cmd.ClipRect.z, cmd.ClipRect.w},
                                 static_cast<std::uint64_t>(cmd.GetTexID()),
                                 cmd.VtxOffset,
                                 cmd.IdxOffset,
                                 cmd.ElemCount,
                                 0});
        }
        lists.push_back(
            ImguiWireList{list->VtxBuffer.Data, list->IdxBuffer.Data, nullptr,
                          static_cast<std::uint32_t>(list->VtxBuffer.Size),
                          static_cast<std::uint32_t>(list->IdxBuffer.Size), 0,
                          static_cast<std::uint32_t>(sizeof(ImDrawIdx))});
    }
    for (std::size_t index = 0; index < lists.size(); ++index) {
        const std::size_t end = index + 1 < lists.size()
                                    ? first_command[index + 1]
                                    : commands.size();
        lists[index].commands = commands.data() + first_command[index];
        lists[index].command_count =
            static_cast<std::uint32_t>(end - first_command[index]);
    }

    const ImguiWireFrame frame{
        {data->DisplayPos.x, data->DisplayPos.y},
        {data->DisplaySize.x, data->DisplaySize.y},
        {data->FramebufferScale.x, data->FramebufferScale.y},
        lists.data(),
        static_cast<std::uint32_t>(lists.size()),
        width,
        height,
        0};
    return voxel_imgui_submit(renderer, &frame) == 0 && serviced;
}

void imgui_bridge_shutdown(std::uint64_t renderer) {
    for (ImTextureData* tex : ImGui::GetPlatformIO().Textures) {
        if (tex->RefCount == 1) {
            destroy_texture(renderer, *tex);
        }
    }
}

} // namespace voxel

#else

namespace voxel {

void imgui_bridge_init() {}

bool imgui_submit_draw_data(std::uint64_t, ImDrawData*, std::uint32_t,
                            std::uint32_t) {
    return true;
}

void imgui_bridge_shutdown(std::uint64_t) {}

} // namespace voxel

#endif
