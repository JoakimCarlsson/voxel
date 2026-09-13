#pragma once

#include <cstdint>

namespace voxel::editor {

struct EditorContext;

void request_hierarchy_rename(std::int32_t node);

void draw_hierarchy_panel(EditorContext& context);
void draw_inspector_panel(EditorContext& context);
void draw_assets_panel(EditorContext& context);
void draw_console_panel(EditorContext& context);

} // namespace voxel::editor
