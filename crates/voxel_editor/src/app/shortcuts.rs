//! The keyboard shortcuts of the editor as data: chords of a physical key and
//! exact modifiers, and the rules that turn a key press into an action.

use voxel_window::{Modifiers, PhysicalKey};

use super::actions::{ActionQueue, EditorAction};

/// The modifier bits a chord compares; any other bit is ignored.
const CHORD_MODIFIERS: u32 =
    Modifiers::SHIFT | Modifiers::CONTROL | Modifiers::ALT | Modifiers::SUPER;
/// No modifier.
const NONE: u32 = 0;
/// Control.
const CTRL: u32 = Modifiers::CONTROL;
/// Control and shift.
const CTRL_SHIFT: u32 = Modifiers::CONTROL | Modifiers::SHIFT;
/// Alt and shift.
const ALT_SHIFT: u32 = Modifiers::ALT | Modifiers::SHIFT;

/// A key with the exact set of modifiers held with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chord {
    /// The physical key.
    pub key: PhysicalKey,
    /// The modifier bits that must be held and no others.
    pub modifiers: u32,
}

impl Chord {
    /// Whether a key press with the held modifiers is this chord.
    pub fn matches(self, key: PhysicalKey, held: Modifiers) -> bool {
        self.key == key && held.0 & CHORD_MODIFIERS == self.modifiers
    }
}

/// A chord bound to an action; viewport-only chords are inactive while the
/// right mouse button navigates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shortcut {
    /// The action the chord requests.
    pub action: EditorAction,
    /// The chord.
    pub chord: Chord,
    /// Whether the chord is skipped while the viewport navigates.
    pub needs_viewport: bool,
}

/// Shorthand for one row of [`SHORTCUTS`].
const fn shortcut(
    action: EditorAction,
    modifiers: u32,
    key: PhysicalKey,
    needs_viewport: bool,
) -> Shortcut {
    Shortcut {
        action,
        chord: Chord { key, modifiers },
        needs_viewport,
    }
}

/// The table of keyboard shortcuts.
pub const SHORTCUTS: [Shortcut; 26] = [
    shortcut(EditorAction::NewScene, CTRL, PhysicalKey::N, false),
    shortcut(EditorAction::OpenDocument, CTRL, PhysicalKey::O, false),
    shortcut(EditorAction::SaveDocument, CTRL, PhysicalKey::S, false),
    shortcut(
        EditorAction::SaveDocumentAs,
        CTRL_SHIFT,
        PhysicalKey::S,
        false,
    ),
    shortcut(EditorAction::CloseDocument, CTRL, PhysicalKey::W, false),
    shortcut(EditorAction::OpenProject, CTRL_SHIFT, PhysicalKey::O, false),
    shortcut(EditorAction::BuildProject, CTRL, PhysicalKey::B, false),
    shortcut(EditorAction::Undo, CTRL, PhysicalKey::Z, false),
    shortcut(EditorAction::Redo, CTRL, PhysicalKey::Y, false),
    shortcut(
        EditorAction::DuplicateSelection,
        CTRL,
        PhysicalKey::D,
        false,
    ),
    shortcut(EditorAction::CopySelection, CTRL, PhysicalKey::C, false),
    shortcut(EditorAction::CutSelection, CTRL, PhysicalKey::X, false),
    shortcut(EditorAction::PasteNodes, CTRL, PhysicalKey::V, false),
    shortcut(
        EditorAction::PasteAsChild,
        CTRL_SHIFT,
        PhysicalKey::V,
        false,
    ),
    shortcut(EditorAction::AddEntity, CTRL_SHIFT, PhysicalKey::N, false),
    shortcut(
        EditorAction::AddChildEntity,
        ALT_SHIFT,
        PhysicalKey::N,
        false,
    ),
    shortcut(
        EditorAction::CreateEmptyParent,
        CTRL_SHIFT,
        PhysicalKey::G,
        false,
    ),
    shortcut(EditorAction::RenameSelection, NONE, PhysicalKey::F2, true),
    shortcut(
        EditorAction::DeleteSelection,
        NONE,
        PhysicalKey::Delete,
        true,
    ),
    shortcut(EditorAction::FocusSelection, NONE, PhysicalKey::F, true),
    shortcut(EditorAction::FocusOrigin, NONE, PhysicalKey::O, true),
    shortcut(EditorAction::ToolSelect, NONE, PhysicalKey::Q, true),
    shortcut(EditorAction::ToolMove, NONE, PhysicalKey::W, true),
    shortcut(EditorAction::ToolRotate, NONE, PhysicalKey::E, true),
    shortcut(EditorAction::ToolRotate, NONE, PhysicalKey::R, true),
    shortcut(EditorAction::ToggleLocalSpace, NONE, PhysicalKey::T, true),
];

/// What shortcut handling needs to know about the editor this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ShortcutContext {
    /// Whether the game process is running, which turns F5 and Escape into Stop.
    pub game_running: bool,
    /// Whether the right mouse button navigates the viewport.
    pub navigating: bool,
    /// Whether a text field has focus, which suppresses every shortcut.
    pub text_input: bool,
}

/// The action a key press requests, if any.
pub fn shortcut_action(
    key: PhysicalKey,
    held: Modifiers,
    context: ShortcutContext,
) -> Option<EditorAction> {
    if context.text_input {
        return None;
    }
    let table = SHORTCUTS.iter().find(|entry| {
        entry.chord.matches(key, held) && !(entry.needs_viewport && context.navigating)
    });
    if let Some(entry) = table {
        return Some(entry.action);
    }
    let held_bits = held.0 & CHORD_MODIFIERS;
    match (key, held_bits) {
        (PhysicalKey::F5, CTRL) => Some(EditorAction::BuildAndPlay),
        (PhysicalKey::F5, bits) if bits == Modifiers::SHIFT => Some(EditorAction::StopGame),
        (PhysicalKey::F5, NONE) if context.game_running => Some(EditorAction::StopGame),
        (PhysicalKey::F5, NONE) => Some(EditorAction::PlayGame),
        (PhysicalKey::Escape, NONE) if context.game_running => Some(EditorAction::StopGame),
        _ => None,
    }
}

/// Queues the actions of the key presses of a frame.
pub fn poll_shortcuts(
    actions: &mut ActionQueue,
    presses: &[(PhysicalKey, Modifiers)],
    context: ShortcutContext,
) {
    for &(key, held) in presses {
        if let Some(action) = shortcut_action(key, held, context) {
            actions.request_plain(action);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A context with the game stopped and nothing navigating.
    const IDLE: ShortcutContext = ShortcutContext {
        game_running: false,
        navigating: false,
        text_input: false,
    };

    /// Builds a modifier set from bits.
    fn held(bits: u32) -> Modifiers {
        Modifiers(bits)
    }

    /// Chords need their exact modifiers.
    #[test]
    fn chords_match_exact_modifiers() {
        let save = shortcut_action(PhysicalKey::S, held(CTRL), IDLE);
        assert_eq!(save, Some(EditorAction::SaveDocument));
        let save_as = shortcut_action(PhysicalKey::S, held(CTRL_SHIFT), IDLE);
        assert_eq!(save_as, Some(EditorAction::SaveDocumentAs));
        assert_eq!(shortcut_action(PhysicalKey::S, held(NONE), IDLE), None);
        assert_eq!(
            shortcut_action(PhysicalKey::Z, held(CTRL | Modifiers::ALT), IDLE),
            None
        );
    }

    /// Every shortcut the action table shows has a chord that requests it.
    #[test]
    fn every_listed_shortcut_has_a_chord() {
        for binding in super::super::actions::ACTION_BINDINGS {
            let Some(text) = binding.shortcut else {
                continue;
            };
            if text.contains("or") || text == "Alt+F4" {
                continue;
            }
            let bound = SHORTCUTS.iter().any(|entry| entry.action == binding.action)
                || matches!(
                    binding.action,
                    EditorAction::BuildAndPlay | EditorAction::PlayGame
                );
            assert!(
                bound,
                "{:?} lists {text} but no chord requests it",
                binding.action
            );
        }
    }

    /// Control+B builds the project.
    #[test]
    fn control_b_builds() {
        assert_eq!(
            shortcut_action(PhysicalKey::B, held(CTRL), IDLE),
            Some(EditorAction::BuildProject)
        );
    }

    /// Text input suppresses every shortcut; navigating suppresses viewport keys.
    #[test]
    fn context_suppresses_shortcuts() {
        let typing = ShortcutContext {
            text_input: true,
            ..IDLE
        };
        assert_eq!(shortcut_action(PhysicalKey::S, held(CTRL), typing), None);
        let navigating = ShortcutContext {
            navigating: true,
            ..IDLE
        };
        assert_eq!(
            shortcut_action(PhysicalKey::W, held(NONE), navigating),
            None
        );
        assert_eq!(
            shortcut_action(PhysicalKey::W, held(NONE), IDLE),
            Some(EditorAction::ToolMove)
        );
        assert_eq!(
            shortcut_action(PhysicalKey::S, held(CTRL), navigating),
            Some(EditorAction::SaveDocument)
        );
    }

    /// F5 plays, stops a running game, and builds with control.
    #[test]
    fn play_keys_follow_the_game_state() {
        let running = ShortcutContext {
            game_running: true,
            ..IDLE
        };
        assert_eq!(
            shortcut_action(PhysicalKey::F5, held(NONE), IDLE),
            Some(EditorAction::PlayGame)
        );
        assert_eq!(
            shortcut_action(PhysicalKey::F5, held(NONE), running),
            Some(EditorAction::StopGame)
        );
        assert_eq!(
            shortcut_action(PhysicalKey::F5, held(CTRL), running),
            Some(EditorAction::BuildAndPlay)
        );
        assert_eq!(
            shortcut_action(PhysicalKey::F5, held(Modifiers::SHIFT), IDLE),
            Some(EditorAction::StopGame)
        );
        assert_eq!(
            shortcut_action(PhysicalKey::Escape, held(NONE), running),
            Some(EditorAction::StopGame)
        );
        assert_eq!(shortcut_action(PhysicalKey::Escape, held(NONE), IDLE), None);
    }

    /// Both rotate keys request the rotate tool and presses queue in order.
    #[test]
    fn polling_queues_presses_in_order() {
        let mut queue = ActionQueue::default();
        poll_shortcuts(
            &mut queue,
            &[
                (PhysicalKey::E, held(NONE)),
                (PhysicalKey::R, held(NONE)),
                (PhysicalKey::A, held(NONE)),
                (PhysicalKey::Z, held(CTRL)),
            ],
            IDLE,
        );
        let actions: Vec<EditorAction> =
            queue.take().iter().map(|request| request.action).collect();
        assert_eq!(
            actions,
            [
                EditorAction::ToolRotate,
                EditorAction::ToolRotate,
                EditorAction::Undo
            ]
        );
    }
}
