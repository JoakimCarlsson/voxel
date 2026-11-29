//! The Publish dialog: where the game goes, what it is called, which scenes it
//! ships and which build, and the state the dialog keeps between frames.

use std::path::PathBuf;

use voxel_document::ProjectSettings;
use voxel_gui::{
    ComboHandle, FieldHandle, FocusId, Interactive, Popup, ScrollHandle, Styled, Tone, button,
    check_row, combo, combo_state, div, field, field_state, h_flex, scroll_area, scroll_state,
    text, v_flex,
};

use super::dialogs::{form_row, modal_box};
use super::message::Message;
use super::state::EditorState;

/// The height of the scrolled list of scenes.
const SCENES_HEIGHT: f32 = 130.0;

/// A scene of the project and whether the published game ships it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublishScene {
    /// The scene relative to the asset root.
    pub path: String,
    /// Whether the game ships it.
    pub included: bool,
}

/// A change made in the Publish dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PublishMessage {
    /// Ship or leave out the scene at an index.
    Scene(usize, bool),
    /// Start the game in the scene at an index.
    First(usize),
    /// Ship the debug build or the release build.
    Debug(bool),
    /// Choose the folder with a file dialog.
    Browse,
    /// Store the choices and publish.
    Confirm,
}

/// What the Publish dialog keeps between frames.
pub struct PublishState {
    /// Whether the dialog is shown.
    pub open: bool,
    /// The folder the game is published into.
    pub folder: FieldHandle,
    /// The name of the game, which names its executable.
    pub name: FieldHandle,
    /// The version of the game.
    pub version: FieldHandle,
    /// Files and folders shipped beside what the scenes refer to, comma
    /// separated.
    pub include: FieldHandle,
    /// The scenes of the project.
    pub scenes: Vec<PublishScene>,
    /// The index of the scene the game starts in.
    pub first: usize,
    /// The first scene choice.
    pub first_combo: ComboHandle,
    /// Whether the debug build is shipped.
    pub debug: bool,
    /// The scroll state of the list of scenes.
    pub scroll: ScrollHandle,
    /// Why the last attempt to publish was refused; empty when it was not.
    pub problem: String,
}

impl Default for PublishState {
    /// A closed dialog with nothing chosen.
    fn default() -> Self {
        Self {
            open: false,
            folder: field_state("", false),
            name: field_state("", false),
            version: field_state("", false),
            include: field_state("", false),
            scenes: Vec::new(),
            first: 0,
            first_combo: combo_state(),
            debug: false,
            scroll: scroll_state(),
            problem: String::new(),
        }
    }
}

/// Replaces the text of a field.
fn set_text(handle: &FieldHandle, value: &str) {
    let mut state = handle.borrow_mut();
    state.edit.set_text(value);
    state.modified = false;
}

/// The trimmed text of a field.
fn text_of(handle: &FieldHandle) -> String {
    handle.borrow().edit.text().trim().to_owned()
}

impl PublishState {
    /// Fills the dialog from the project's settings, its scenes, and the
    /// folder and build of the last publish.
    pub fn load(
        &mut self,
        project: &ProjectSettings,
        scenes: Vec<String>,
        folder: &str,
        debug: bool,
    ) {
        set_text(&self.folder, folder);
        set_text(&self.name, &project.name);
        set_text(&self.version, &project.version);
        set_text(&self.include, &project.publish_include.join(", "));
        self.first = scenes
            .iter()
            .position(|path| *path == project.startup_scene)
            .unwrap_or(0);
        self.scenes = scenes
            .into_iter()
            .map(|path| PublishScene {
                included: project.publish_scenes.is_empty()
                    || project.publish_scenes.contains(&path),
                path,
            })
            .collect();
        self.debug = debug;
        self.problem.clear();
    }

    /// Shows a folder in the folder field.
    pub fn set_folder(&self, folder: &str) {
        set_text(&self.folder, folder);
    }

    /// Stores the dialog's choices in the project's settings and returns the
    /// folder to publish into. Every scene checked is stored as no list, which
    /// keeps shipping scenes added later.
    ///
    /// # Errors
    ///
    /// When no folder is named or no scene is checked; the settings are then
    /// left as they were.
    pub fn apply(&self, project: &mut ProjectSettings) -> Result<PathBuf, String> {
        let folder = text_of(&self.folder);
        if folder.is_empty() {
            return Err("Choose a folder to publish into".to_owned());
        }
        let included: Vec<String> = self
            .scenes
            .iter()
            .filter(|scene| scene.included)
            .map(|scene| scene.path.clone())
            .collect();
        if included.is_empty() && !self.scenes.is_empty() {
            return Err("Check at least one scene to publish".to_owned());
        }
        let name = text_of(&self.name);
        if !name.is_empty() {
            project.name = name;
        }
        let version = text_of(&self.version);
        if !version.is_empty() {
            project.version = version;
        }
        project.publish_scenes = if included.len() == self.scenes.len() {
            Vec::new()
        } else {
            included
        };
        project.publish_include = text_of(&self.include)
            .split(',')
            .map(str::trim)
            .filter(|entry| !entry.is_empty())
            .map(str::to_owned)
            .collect();
        if let Some(first) = self.scenes.get(self.first) {
            project.startup_scene.clone_from(&first.path);
        }
        Ok(PathBuf::from(folder))
    }
}

/// The Publish dialog as a popup, when it is open.
pub fn publish_popup(state: &EditorState) -> Option<Popup<Message>> {
    let publish = &state.shell.publish;
    if !publish.open {
        return None;
    }
    let paths: Vec<String> = publish
        .scenes
        .iter()
        .map(|scene| scene.path.clone())
        .collect();
    let mut scenes = v_flex::<Message>().gap(2.0);
    for (index, scene) in publish.scenes.iter().enumerate() {
        scenes = scenes.child(
            check_row::<Message>(scene.path.clone(), scene.included).on_toggle(move |included| {
                Message::Publish(PublishMessage::Scene(index, included))
            }),
        );
    }
    let folder = h_flex::<Message>()
        .items_center()
        .gap(6.0)
        .child(
            div().grow().child(
                field::<Message>(FocusId::named("publish.folder"), publish.folder.clone())
                    .placeholder("Where the game goes"),
            ),
        )
        .child(
            button::<Message>("Browse...")
                .w(90.0)
                .on_click(Message::Publish(PublishMessage::Browse)),
        );
    let mut body = v_flex::<Message>()
        .gap(6.0)
        .child(form_row("Folder", folder))
        .child(form_row(
            "Name",
            field::<Message>(FocusId::named("publish.name"), publish.name.clone()),
        ))
        .child(form_row(
            "Version",
            field::<Message>(FocusId::named("publish.version"), publish.version.clone())
                .placeholder("0.1.0"),
        ))
        .child(form_row(
            "First scene",
            combo::<Message, _>(
                FocusId::named("publish.first"),
                publish.first_combo.clone(),
                paths,
                (publish.first < publish.scenes.len()).then_some(publish.first),
            )
            .on_select(|index| Message::Publish(PublishMessage::First(index))),
        ))
        .child(div().h(4.0))
        .child(text("Scenes to ship, with everything they refer to").secondary())
        .child(
            div()
                .h(SCENES_HEIGHT)
                .child(scroll_area::<Message>(publish.scroll.clone(), scenes)),
        )
        .child(form_row(
            "Also include",
            field::<Message>(FocusId::named("publish.include"), publish.include.clone())
                .placeholder("prefabs/spawned, audio/music.ogg"),
        ))
        .child(
            check_row::<Message>("Debug build", publish.debug)
                .on_toggle(|debug| Message::Publish(PublishMessage::Debug(debug))),
        );
    if !publish.problem.is_empty() {
        body = body.child(text(publish.problem.clone()).small().tone(Tone::Error));
    }
    let confirm = button::<Message>("Publish")
        .primary()
        .w(110.0)
        .on_click(Message::Publish(PublishMessage::Confirm));
    let cancel = button::<Message>("Cancel")
        .w(110.0)
        .on_click(Message::ShowPublish(false));
    Some(modal_box(
        &state.theme,
        "Publish Game",
        body,
        Message::ShowPublish(false),
        vec![Box::new(cancel), Box::new(confirm)],
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A project with two scenes that starts in the second.
    fn project() -> ProjectSettings {
        ProjectSettings {
            name: "Demo".to_owned(),
            startup_scene: "scenes/b.scene".to_owned(),
            ..ProjectSettings::default()
        }
    }

    /// The scenes of the project.
    fn scenes() -> Vec<String> {
        vec!["scenes/a.scene".to_owned(), "scenes/b.scene".to_owned()]
    }

    /// The dialog loads the project, and applying it unchanged stores no scene
    /// list and keeps the startup scene.
    #[test]
    fn loads_and_applies_unchanged() {
        let mut state = PublishState::default();
        let mut project = project();
        state.load(&project, scenes(), "/games/demo", true);
        assert_eq!(state.first, 1);
        assert!(state.debug);
        assert!(state.scenes.iter().all(|scene| scene.included));
        assert_eq!(state.apply(&mut project), Ok(PathBuf::from("/games/demo")));
        assert!(project.publish_scenes.is_empty());
        assert_eq!(project.startup_scene, "scenes/b.scene");
        assert_eq!(project.name, "Demo");
    }

    /// The choices reach the settings: the name, the version, the scenes
    /// checked, the first scene and the included paths.
    #[test]
    fn applies_the_choices() {
        let mut state = PublishState::default();
        let mut project = project();
        state.load(&project, scenes(), "out", false);
        set_text(&state.name, "My Game");
        set_text(&state.version, "1.2.0");
        set_text(&state.include, "prefabs, , audio/music.ogg");
        state.scenes[1].included = false;
        state.first = 0;
        assert!(state.apply(&mut project).is_ok());
        assert_eq!(project.name, "My Game");
        assert_eq!(project.version, "1.2.0");
        assert_eq!(project.publish_scenes, ["scenes/a.scene"]);
        assert_eq!(project.publish_include, ["prefabs", "audio/music.ogg"]);
        assert_eq!(project.startup_scene, "scenes/a.scene");
    }

    /// No folder and no checked scene are refused and change nothing.
    #[test]
    fn refuses_without_a_folder_or_a_scene() {
        let mut state = PublishState::default();
        let mut project = project();
        state.load(&project, scenes(), "", false);
        assert!(state.apply(&mut project).is_err());
        state.set_folder("out");
        for scene in &mut state.scenes {
            scene.included = false;
        }
        assert!(state.apply(&mut project).is_err());
        assert_eq!(project, self::project());
    }
}
