#pragma once

#include "app/actions.hpp"

#include <voxel/component_type.hpp>
#include <voxel/guid.hpp>

namespace voxel::editor {

struct EditorContext;

/**
 * @brief Returns the icon glyph standing for a component type.
 *
 * The hierarchy row and the inspector header share it, so both agree on what a
 * camera or a light looks like.
 *
 * @param type Component type, or null for one with no registered schema.
 * @return The glyph text.
 */
[[nodiscard]] const char* component_glyph(const ComponentTypeDescriptor* type);

void request_hierarchy_rename(Guid node);
void draw_create_menu(EditorContext& context, EditorAction action,
                      bool enabled);

void draw_hierarchy_panel(EditorContext& context);
void draw_inspector_panel(EditorContext& context);
void draw_project_panel(EditorContext& context);
void draw_console_panel(EditorContext& context);
void draw_profiler_panel(EditorContext& context);

} // namespace voxel::editor
