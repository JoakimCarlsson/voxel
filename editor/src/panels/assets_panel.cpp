#include "app/asset_watch.hpp"
#include "app/console_log.hpp"
#include "app/editor_context.hpp"
#include "app/theme.hpp"
#include "document/prefab_edit.hpp"
#include "panels/panels.hpp"
#include "panels/search.hpp"

#include <algorithm>
#include <array>
#include <cstddef>
#include <imgui.h>
#include <memory>
#include <string>
#include <utility>
#include <vector>

namespace voxel::editor {
namespace {

constexpr std::size_t filter_capacity = 128;
constexpr const char* asset_payload = "voxel.editor.asset";

struct ScoredAsset {
    const AssetEntry* entry{};
    float score{};
};

[[nodiscard]] PrefabNode vox_node_for(const AssetEntry& entry) {
    PrefabNode node;
    node.kind = PrefabNodeKind::Vox;
    node.name = std::filesystem::path{entry.relative}.stem().string();
    node.vox.file = entry.relative;
    return node;
}

[[nodiscard]] PrefabNode instance_node_for(const AssetEntry& entry) {
    PrefabNode node;
    node.kind = PrefabNodeKind::Instance;
    node.name = std::filesystem::path{entry.relative}.stem().string();
    node.instance = entry.relative;
    return node;
}

} // namespace

void draw_assets_panel(EditorContext& context) {
    if (context.asset_watch.root().empty()) {
        ImGui::TextDisabled("No project open");
        return;
    }

    static std::array<char, filter_capacity> filter{};
    ImGui::SetNextItemWidth(-ImGui::GetFrameHeight() -
                            ImGui::GetStyle().ItemSpacing.x);
    ImGui::InputTextWithHint("##filter", "Search assets", filter.data(),
                             filter.size());
    ImGui::SameLine();
    if (ImGui::Button("R")) {
        context.asset_watch.scan();
    }
    if (ImGui::IsItemHovered()) {
        ImGui::SetTooltip("Rescan the project");
    }

    const std::string_view query{filter.data()};
    std::vector<ScoredAsset> matches;
    matches.reserve(context.asset_watch.entries().size());
    for (const AssetEntry& entry : context.asset_watch.entries()) {
        const std::optional<float> score =
            subsequence_score(query, entry.relative);
        if (score.has_value()) {
            matches.push_back(ScoredAsset{&entry, *score});
        }
    }
    std::ranges::stable_sort(matches,
                             [](const ScoredAsset& a, const ScoredAsset& b) {
                                 return a.score > b.score;
                             });

    if (!ImGui::BeginChild("list", ImVec2{0.0F, 0.0F},
                           ImGuiChildFlags_Borders)) {
        ImGui::EndChild();
        return;
    }
    for (const ScoredAsset& match : matches) {
        const AssetEntry& entry = *match.entry;
        ImGui::PushID(entry.relative.c_str());
        const bool is_prefab = entry.kind == AssetKind::Prefab;
        ImGui::PushStyleColor(
            ImGuiCol_Text,
            to_vec4(is_prefab ? palette().accent : palette().text));
        ImGui::Selectable(entry.relative.c_str());
        ImGui::PopStyleColor();

        if (ImGui::BeginDragDropSource()) {
            ImGui::SetDragDropPayload(asset_payload, entry.relative.c_str(),
                                      entry.relative.size() + 1);
            ImGui::TextUnformatted(entry.relative.c_str());
            ImGui::EndDragDropSource();
        }

        if (ImGui::IsItemHovered() &&
            ImGui::IsMouseDoubleClicked(ImGuiMouseButton_Left)) {
            if (is_prefab) {
                context.actions.request(EditorAction::OpenDocument,
                                        entry.relative);
            } else if (Document* document = context.document();
                       document != nullptr) {
                document->apply(std::make_unique<AddNodeCommand>(
                    vox_node_for(entry), document->selection().primary(),
                    "Add Asset"));
            }
        }

        if (ImGui::BeginPopupContextItem("asset_menu")) {
            Document* document = context.document();
            if (ImGui::MenuItem("Add to scene") && document != nullptr) {
                document->apply(std::make_unique<AddNodeCommand>(
                    is_prefab ? instance_node_for(entry) : vox_node_for(entry),
                    document->selection().primary(), "Add Asset"));
            }
            if (is_prefab && ImGui::MenuItem("Open as scene")) {
                context.actions.request(EditorAction::OpenDocument,
                                        entry.relative);
            }
            ImGui::EndPopup();
        }
        ImGui::PopID();
    }
    ImGui::EndChild();
}

} // namespace voxel::editor
