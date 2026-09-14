#pragma once

#include "app/actions.hpp"

#include <voxel/guid.hpp>

namespace voxel::editor {

struct EditorContext;

void request_hierarchy_rename(Guid node);
void draw_create_menu(EditorContext& context, EditorAction action,
                      bool enabled);

void draw_hierarchy_panel(EditorContext& context);
void draw_inspector_panel(EditorContext& context);
void draw_project_panel(EditorContext& context);
void draw_console_panel(EditorContext& context);

} // namespace voxel::editor
