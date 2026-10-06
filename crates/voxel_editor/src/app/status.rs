//! The status bar: the document, the tool space, the game and build state and
//! the attached session.

use voxel_gui::{Div, Element, Tone, status_bar, status_divider, status_text, text};

use super::message::Message;
use super::state::EditorState;
use crate::viewport::transform_gizmo::GizmoSpace;

/// A piece of the status bar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Segment {
    /// The words.
    pub text: String,
    /// Whether the segment is highlighted with the accent.
    pub accent: bool,
    /// Whether the segment sits at the right end.
    pub right: bool,
}

/// A segment on the left in the ordinary tone.
fn plain(text: String) -> Segment {
    Segment {
        text,
        accent: false,
        right: false,
    }
}

/// The progress words of the build under way.
fn build_progress(state: &EditorState) -> String {
    let builder = &state.context.builder;
    if builder.total() > 0 {
        format!(
            "{} {}/{}",
            builder.status(),
            builder.done(),
            builder.total()
        )
    } else {
        format!("{}...", builder.status())
    }
}

/// The segments of the bar for the editor now.
pub fn segments(state: &EditorState) -> Vec<Segment> {
    let context = &state.context;
    let mut all = Vec::new();
    all.push(match context.documents.current() {
        None => plain("No document".to_owned()),
        Some(document) => {
            let history = if document.history().can_undo() {
                document.history().undo_name().to_owned()
            } else {
                "no history".to_owned()
            };
            plain(format!(
                "{}  |  {} entities  |  {} prefab instances  |  {}",
                document.tab_label(),
                document.content().entities.len(),
                document.content().instances.len(),
                history
            ))
        }
    });
    let space = match state.viewport.space() {
        GizmoSpace::Local => "local",
        GizmoSpace::World => "world",
    };
    let game = if context.launcher.running() {
        "game running"
    } else {
        "game stopped"
    };
    all.push(plain(format!("{space}  |  {game}")));
    if context.builder.running() {
        all.push(Segment {
            text: build_progress(state),
            accent: true,
            right: false,
        });
    }
    if !context.settings.allow_attach {
        all.push(Segment {
            text: "attach refused".to_owned(),
            accent: false,
            right: true,
        });
    } else if context.session.listening() {
        all.push(Segment {
            text: format!(
                "session {}  |  {} edit(s) attached",
                context.session.name(),
                context.session.served()
            ),
            accent: true,
            right: true,
        });
    }
    all
}

/// The status bar element.
pub fn view(state: &EditorState) -> Div<Message> {
    let theme = &state.theme;
    let mut left: Vec<Box<dyn Element<Message>>> = Vec::new();
    let mut right: Vec<Box<dyn Element<Message>>> = Vec::new();
    for segment in segments(state) {
        let label = if segment.accent {
            text(segment.text).small().tone(Tone::Accent)
        } else {
            status_text(segment.text)
        };
        let side = if segment.right { &mut right } else { &mut left };
        if !side.is_empty() {
            side.push(Box::new(status_divider::<Message>(theme)));
        }
        side.push(Box::new(label));
    }
    status_bar(theme, left, right)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh editor shows its document, the tool space and a refused or
    /// listening session.
    #[test]
    fn a_fresh_editor_reports_its_document() {
        let mut state = crate::app::tests::editor_state();
        let shown = segments(&state);
        assert!(shown[0].text.contains("entities"));
        assert!(shown[1].text.contains("game stopped"));
        state.context.settings.allow_attach = false;
        let refused = segments(&state);
        assert!(
            refused
                .iter()
                .any(|segment| segment.text == "attach refused")
        );
    }

    /// With no document the bar says so.
    #[test]
    fn no_document_is_said() {
        let mut state = crate::app::tests::editor_state();
        state.context.documents.close(0);
        assert_eq!(segments(&state)[0].text, "No document");
    }
}
