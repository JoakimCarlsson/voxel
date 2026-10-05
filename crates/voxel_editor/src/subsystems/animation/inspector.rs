//! The animation player inspector: the schema rows and the list of clips, each
//! with a button that opens it in the Animation panel.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::SystemTime;

use voxel_authoring::document::ComponentTarget;
use voxel_document::builtin_schema::ANIMATION_PLAYER;
use voxel_document::{AssetReference, read_clip_text, read_text_file};
use voxel_gui::{Interactive, PropertyRow, Styled, button, h_flex, separator_text, text};

use super::panel::Message as AnimationMessage;
use crate::app::context::EditorContext;
use crate::app::message::Message;
use crate::app::subsystem::{InspectorContribution, SubsystemRegistry};
use crate::panels::Message as PanelMessage;
use crate::panels::property_table::RowContext;

/// The clip names read so far by project path, with the modification time of
/// the file they were read at.
type NameCache = HashMap<String, (Option<SystemTime>, String)>;

thread_local! {
    /// The names of the clips the inspector listed; the editor is single
    /// threaded.
    static NAMES: RefCell<NameCache> = RefCell::new(HashMap::new());
}

/// The display name of the clip at a project path, empty when the file cannot
/// be read as a clip.
fn clip_name(context: &EditorContext, path: &str) -> String {
    let file = context.assets.root().join(path);
    let modified = std::fs::metadata(&file)
        .and_then(|metadata| metadata.modified())
        .ok();
    NAMES.with(|names| {
        let mut names = names.borrow_mut();
        if let Some((seen, name)) = names.get(path)
            && *seen == modified
        {
            return name.clone();
        }
        let name = read_text_file(&file)
            .and_then(|text| read_clip_text(&text))
            .map(|clip| clip.name)
            .unwrap_or_default();
        names.insert(path.to_owned(), (modified, name.clone()));
        name
    })
}

/// The line listing one clip reference, and the project path it names, empty
/// when the reference does not resolve.
pub fn clip_line(context: &EditorContext, reference: &AssetReference) -> (String, String) {
    let path = if reference.asset.valid() {
        context.assets.index().path_for(reference.asset).to_owned()
    } else {
        String::new()
    };
    if path.is_empty() {
        let label = if reference.last_known_path.is_empty() {
            "(no clip)".to_owned()
        } else {
            reference.last_known_path.clone()
        };
        return (label, path);
    }
    let name = clip_name(context, &path);
    let label = if name.is_empty() {
        path.clone()
    } else {
        format!("{name}  ({path})")
    };
    (label, path)
}

/// The message that opens a clip in the Animation panel.
fn open(path: String) -> Message {
    Message::Panel(PanelMessage::Animation(AnimationMessage::OpenClip(path)))
}

/// The inspector of animation player components.
pub struct AnimationPlayerInspector;

impl InspectorContribution for AnimationPlayerInspector {
    /// The animation player component key.
    fn component_type(&self) -> &str {
        ANIMATION_PLAYER
    }

    /// The schema rows followed by the clips, each with an Edit button.
    fn inspect(&self, cx: &RowContext<'_>, target: ComponentTarget) -> Vec<PropertyRow<Message>> {
        let mut rows = cx.component_rows(target);
        let Some(component) = cx.component(&target) else {
            return rows;
        };
        let Some(clips) = component
            .properties
            .iter()
            .find(|entry| entry.key == "clips")
            .map(|entry| &entry.value)
        else {
            return rows;
        };
        rows.push(voxel_gui::property_span(separator_text("Clips")));
        for item in &clips.items {
            let (label, path) = clip_line(cx.editor(), &item.asset);
            let mut line = h_flex::<Message>().gap(6.0).child(text(label));
            if !path.is_empty() {
                line = line.child(button::<Message>("Edit").on_click(open(path)));
            }
            rows.push(voxel_gui::property_span(line));
        }
        rows
    }
}

/// Registers the animation player inspector.
pub fn register(registry: &mut SubsystemRegistry) {
    registry.add_inspector(Box::new(AnimationPlayerInspector));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::state::EditorState;
    use crate::app::tests::editor_state;

    /// A reference that resolves to nothing shows its last known path, or a
    /// placeholder, and offers no clip to open.
    #[test]
    fn unresolved_references_have_no_path() {
        let state = editor_state();
        let empty = AssetReference::default();
        assert_eq!(
            clip_line(&state.context, &empty),
            ("(no clip)".to_owned(), String::new())
        );
        let remembered = AssetReference {
            last_known_path: "anims/gone.anim".to_owned(),
            ..AssetReference::default()
        };
        assert_eq!(
            clip_line(&state.context, &remembered),
            ("anims/gone.anim".to_owned(), String::new())
        );
    }

    /// The built-in subsystems contribute the animation player inspector.
    #[test]
    fn the_inspector_is_registered() {
        let state: EditorState = editor_state();
        assert!(state.subsystems.inspector(ANIMATION_PLAYER).is_some());
    }

    /// Its Edit button's message opens the clip in the Animation panel.
    #[test]
    fn edit_opens_the_clip() {
        let mut state = editor_state();
        crate::subsystems::animation::panel::update(
            &mut state,
            AnimationMessage::OpenClip("anims/swing.anim".to_owned()),
        );
        assert_eq!(state.animation.request.requested(), "anims/swing.anim");
    }
}
