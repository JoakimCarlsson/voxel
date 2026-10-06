//! Glyphs of the Lucide icon font. Each constant is named after what the editor
//! uses it for, and the comment on it names the upstream icon, so a glyph can be
//! swapped by looking that name up in the font's `codepoints.json`.

/// The first code point of the Private Use Area span the icon glyphs fall in.
pub const ICON_RANGE_FIRST: u32 = 0xE061;
/// The last code point of the Private Use Area span the icon glyphs fall in.
pub const ICON_RANGE_LAST: u32 = 0xE3E8;

/// The `box` icon: a plain entity.
pub const ENTITY: &str = "\u{E061}";

/// The `boxes` icon: a voxel model.
pub const VOXEL: &str = "\u{E2D0}";

/// The `package` icon: a prefab instance.
pub const PREFAB: &str = "\u{E129}";

/// The `film` icon: the document root row.
pub const SCENE: &str = "\u{E0D0}";

/// The `camera` icon: a camera.
pub const CAMERA: &str = "\u{E064}";

/// The `sun` icon: a directional light.
pub const SUN: &str = "\u{E178}";

/// The `lightbulb` icon: a point light.
pub const BULB: &str = "\u{E1C2}";

/// The `lamp` icon: a spot light.
pub const LAMP: &str = "\u{E2D8}";

/// The `file-code` icon: a game behaviour.
pub const SCRIPT: &str = "\u{E0C3}";

/// The `component` icon: a component with no icon of its own.
pub const COMPONENT: &str = "\u{E2AD}";

/// The `eye` icon: an active node.
pub const EYE: &str = "\u{E0BA}";

/// The `eye-off` icon: an inactive node.
pub const EYE_OFF: &str = "\u{E0BB}";

/// The `plus` icon: the Create button.
pub const PLUS: &str = "\u{E13D}";

/// The `search` icon: the filter field.
pub const SEARCH: &str = "\u{E151}";

/// The `ellipsis-vertical` icon: a component's own menu.
pub const KEBAB: &str = "\u{E0B7}";

/// The `rotate-ccw` icon: Reset.
pub const RESET: &str = "\u{E148}";

/// The `trash-2` icon: Remove.
pub const TRASH: &str = "\u{E18E}";

/// The `chevron-up` icon: Move Up.
pub const UP: &str = "\u{E070}";

/// The `chevron-down` icon: Move Down.
pub const DOWN: &str = "\u{E06D}";

/// The `copy` icon: Copy Component.
pub const COPY: &str = "\u{E09E}";

/// The `clipboard-paste` icon: Paste Component Values.
pub const PASTE: &str = "\u{E3E8}";

/// The `volume-2` icon: an audio source.
pub const AUDIO: &str = "\u{E1AB}";

/// The `ear` icon: an audio listener.
pub const LISTENER: &str = "\u{E382}";

/// The `list-music` icon: an audio selection resource.
pub const AUDIO_LIST: &str = "\u{E2E0}";

/// The `film` icon: an animation clip.
pub const ANIMATION: &str = "\u{E0D0}";

/// The `waves` icon: an acoustic zone.
pub const ZONE: &str = "\u{E283}";

/// The `flame` icon: a particle effect or emitter.
pub const PARTICLES: &str = "\u{E0D2}";

/// The `folder` icon: a project folder.
pub const FOLDER: &str = "\u{E0D7}";

/// The `file` icon: a file with no icon of its own.
pub const FILE: &str = "\u{E0C0}";

/// The `file-text` icon: a readable text file.
pub const TEXT: &str = "\u{E0CC}";

/// The `grip-vertical` icon: a drag handle.
pub const GRIP: &str = "\u{E0EB}";
