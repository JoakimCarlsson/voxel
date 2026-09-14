#include "app/asset_watch.hpp"
#include "app/console_log.hpp"
#include "app/editor_context.hpp"
#include "app/theme.hpp"
#include "document/document_edit.hpp"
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
#include <voxel/asset_library.hpp>

namespace voxel::editor {
namespace {

constexpr std::size_t filter_capacity = 128;
constexpr const char* asset_payload = "voxel.editor.asset";

struct ScoredAsset {
    const AssetEntry* entry{};
    float score{};
};

[[nodiscard]] AssetReference reference_for(EditorContext& context,
                                           const AssetEntry& entry) {
    return AssetReference{context.assets.index().id_for(entry.relative),
                          entry.relative};
}

void place(EditorContext& context, const AssetEntry& entry) {
    Document* document = context.document();
    if (document == nullptr) {
        return;
    }
    const AssetReference reference = reference_for(context, entry);
    if (!reference.asset.valid()) {
        context.console.error("No .meta sidecar for " + entry.relative);
        return;
    }
    DocumentState next = document->state();
    const std::string name =
        std::filesystem::path{entry.relative}.stem().string();
    Guid added{};
    if (entry.kind == AssetKind::Prefab) {
        PrefabInstanceRecord instance = prefab_instance(name, reference);
        added = instance.id;
        next.content.instances.push_back(std::move(instance));
    } else {
        EntityRecord created = vox_entity(context.components, name, reference);
        added = created.id;
        next.content.entities.push_back(std::move(created));
    }
    document->apply(std::make_unique<ReplaceStateCommand>(std::move(next),
                                                          "Add Asset", added));
    document->selection().set(added);
    context.console.info("Added " + entry.relative);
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
        context.assets.rescan();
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
        const bool document_asset = entry.kind != AssetKind::Vox;
        ImGui::PushStyleColor(
            ImGuiCol_Text,
            to_vec4(document_asset ? palette().accent : palette().text));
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
            if (entry.kind == AssetKind::Scene ||
                entry.kind == AssetKind::Prefab) {
                context.actions.request(EditorAction::OpenDocument,
                                        entry.relative);
            } else {
                place(context, entry);
            }
        }

        if (ImGui::BeginPopupContextItem("asset_menu")) {
            if (ImGui::MenuItem("Add to document")) {
                place(context, entry);
            }
            if (document_asset && ImGui::MenuItem("Open")) {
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
