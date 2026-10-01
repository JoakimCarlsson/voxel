#pragma once

// Glyphs from the Lucide icon font, merged into the interface font's atlas by
// `load_interface_font`. Each name here is the upstream icon's own name, so a
// glyph can be swapped by looking that name up in the font's codepoints.json.

// box - a plain entity
#define VOXEL_ICON_ENTITY "\xEE\x81\xA1"
// boxes - a voxel model
#define VOXEL_ICON_VOXEL "\xEE\x8B\x90"
// package - a prefab instance
#define VOXEL_ICON_PREFAB "\xEE\x84\xA9"
// film - the document root row
#define VOXEL_ICON_SCENE "\xEE\x83\x90"
// camera - a camera
#define VOXEL_ICON_CAMERA "\xEE\x81\xA4"
// sun - a directional light
#define VOXEL_ICON_SUN "\xEE\x85\xB8"
// lightbulb - a point light
#define VOXEL_ICON_BULB "\xEE\x87\x82"
// lamp - a spot light
#define VOXEL_ICON_LAMP "\xEE\x8B\x98"
// file-code - a game behaviour
#define VOXEL_ICON_SCRIPT "\xEE\x83\x83"
// component - a component with no icon of its own
#define VOXEL_ICON_COMPONENT "\xEE\x8A\xAD"
// eye - an active node
#define VOXEL_ICON_EYE "\xEE\x82\xBA"
// eye-off - an inactive node
#define VOXEL_ICON_EYE_OFF "\xEE\x82\xBB"
// plus - the Create button
#define VOXEL_ICON_PLUS "\xEE\x84\xBD"
// search - the filter field
#define VOXEL_ICON_SEARCH "\xEE\x85\x91"
// ellipsis-vertical - a component's own menu
#define VOXEL_ICON_KEBAB "\xEE\x82\xB7"
// rotate-ccw - Reset
#define VOXEL_ICON_RESET "\xEE\x85\x88"
// trash-2 - Remove
#define VOXEL_ICON_TRASH "\xEE\x86\x8E"
// chevron-up - Move Up
#define VOXEL_ICON_UP "\xEE\x81\xB0"
// chevron-down - Move Down
#define VOXEL_ICON_DOWN "\xEE\x81\xAD"
// copy - Copy Component
#define VOXEL_ICON_COPY "\xEE\x82\x9E"
// clipboard-paste - Paste Component Values
#define VOXEL_ICON_PASTE "\xEE\x8F\xA8"
// volume-2 - an audio source
#define VOXEL_ICON_AUDIO "\xEE\x86\xAB"
// ear - an audio listener
#define VOXEL_ICON_LISTENER "\xEE\x8E\x82"
// list-music - an audio selection resource
#define VOXEL_ICON_AUDIO_LIST "\xEE\x8B\xA0"
// film - an animation clip
#define VOXEL_ICON_ANIMATION "\xEE\x83\x90"
// waves - an acoustic zone
#define VOXEL_ICON_ZONE "\xEE\x8A\x83"
// flame - a particle effect or emitter
#define VOXEL_ICON_PARTICLES "\xEE\x83\x92"
// folder - a project folder
#define VOXEL_ICON_FOLDER "\xEE\x83\x97"
// file - a file with no icon of its own
#define VOXEL_ICON_FILE "\xEE\x83\x80"
// file-text - a readable text file
#define VOXEL_ICON_TEXT "\xEE\x83\x8C"
// grip-vertical - a drag handle
#define VOXEL_ICON_GRIP "\xEE\x83\xAB"

namespace voxel::editor {

/** @brief The first and last code points of the Private Use Area span the icon
 * glyphs fall in. */
inline constexpr unsigned int icon_range_first = 0xE061;
inline constexpr unsigned int icon_range_last = 0xE3E8;

/** @brief Tells whether the icon font has been merged into the interface font's
 * atlas. */
[[nodiscard]] bool icons_available() noexcept;

/**
 * @brief Returns the glyph when the icon font loaded and an empty string
 * otherwise, so a call site can concatenate unconditionally and fall back to
 * text alone.
 * @param glyph One of the VOXEL_ICON glyph strings.
 */
[[nodiscard]] const char* icon(const char* glyph) noexcept;

} // namespace voxel::editor
