//! The Audio Resource panel: the open `.audio` resource's selection settings
//! and clip entries, with clips dropped onto entries from the Project panel.

use std::any::Any;
use std::cell::RefCell;

use voxel_audio::SelectionMode;
use voxel_document::AssetReference;
use voxel_gui::{
    ComboHandle, DragHandle, Element, FocusId, Gesture, Interactive, ScrollHandle, States, Styled,
    ValueRange, button, combo, combo_state, div, drag_value, h_flex, property_row, property_table,
    scroll_area, scroll_state, separator, separator_text, text, v_flex,
};

use super::assets::{BufferedConsole, ProjectAudioAssets};
use super::host::{AudioAssets, Console};
use super::preview::with_audio_preview;
use super::resource::{
    AVOID_RECENT_MAXIMUM, AudioResourceEditor, MODE_LABELS, mode_at, mode_index,
};
use crate::app::message::Message as AppMessage;
use crate::app::state::EditorState;
use crate::panels::payload::Dragged;
use crate::panels::registry::{PanelEntry, Slot, View};
use crate::panels::{Custom, open_request};

/// The panel's id.
pub const PANEL: &str = "audio_resource";

/// Which range of the resource a value edits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    /// The minimum gain.
    GainMinimum,
    /// The maximum gain.
    GainMaximum,
    /// The minimum pitch.
    PitchMinimum,
    /// The maximum pitch.
    PitchMaximum,
    /// How many recent entries are avoided.
    AvoidRecent,
    /// The weight of an entry.
    EntryWeight(usize),
    /// The gain of an entry.
    EntryGain(usize),
}

/// A message of the Audio Resource panel.
#[derive(Clone, Debug)]
pub enum Message {
    /// Saves the resource.
    Save,
    /// Reloads the resource, discarding edits.
    Revert,
    /// Plays the resource in the preview mixer.
    Preview,
    /// Stops the preview.
    Stop,
    /// Plays the clip or resource a reference names.
    PreviewReference(AssetReference),
    /// Mutes or unmutes the preview.
    Mute(bool),
    /// Chooses the selection mode by its index.
    Mode(usize),
    /// A step of editing a value.
    Value(Field, Gesture<f64>),
    /// Plays the clip of an entry.
    PlayEntry(usize),
    /// Moves an entry up.
    MoveUp(usize),
    /// Removes an entry.
    Remove(usize),
    /// Appends an entry.
    AddEntry,
    /// An asset was dropped on an entry.
    Drop(usize, String),
}

/// What the panel keeps between frames.
struct Shared {
    /// The resource being edited.
    editor: AudioResourceEditor,
    /// The scroll position.
    scroll: ScrollHandle,
    /// The state of the mode combo.
    mode: ComboHandle,
    /// The states of the value fields.
    values: States<voxel_gui::DragState>,
}

thread_local! {
    /// The panel's state; the editor is single threaded.
    static SHARED: RefCell<Shared> = RefCell::new(Shared {
        editor: AudioResourceEditor::default(),
        scroll: scroll_state(),
        mode: combo_state(),
        values: States::new(),
    });
}

/// Runs an action on the resource editor.
pub fn with_editor<T>(action: impl FnOnce(&mut AudioResourceEditor) -> T) -> T {
    SHARED.with(|shared| action(&mut shared.borrow_mut().editor))
}

/// Wraps a panel message for the application.
pub fn wrap(message: Message) -> AppMessage {
    Custom::message(PANEL, message)
}

/// Serves the requests to open a resource or to play a file: the ones queued by
/// the Project panel and the one left by [`super::resource::open_audio_resource`].
pub fn serve_requests(context: &mut crate::app::context::EditorContext) {
    let mut console = BufferedConsole::default();
    {
        let mut assets = ProjectAudioAssets::new(context);
        let queued = open_request::take_requests();
        for request in queued {
            match request {
                open_request::OpenRequest::AudioResource(path) => {
                    super::resource::open_audio_resource(&path);
                }
                open_request::OpenRequest::PreviewAudio(path) => {
                    with_audio_preview(|preview| {
                        preview.play_path(&mut assets, &mut console, &path);
                    });
                }
                other => open_request::request(other),
            }
        }
        with_editor(|editor| editor.take_request(&assets));
    }
    console.flush(&mut context.console);
}

/// Applies a message of the panel.
pub fn update(state: &mut EditorState, payload: &dyn Any) {
    let Some(message) = payload.downcast_ref::<Message>() else {
        return;
    };
    let context = &mut state.context;
    let mut console = BufferedConsole::default();
    {
        let mut assets = ProjectAudioAssets::new(context);
        SHARED.with(|shared| {
            let editor = &mut shared.borrow_mut().editor;
            apply(editor, &mut assets, &mut console, message);
        });
    }
    console.flush(&mut context.console);
}

/// Applies a message to the editor with the project's assets.
pub fn apply(
    editor: &mut AudioResourceEditor,
    assets: &mut dyn AudioAssets,
    console: &mut dyn Console,
    message: &Message,
) {
    match message {
        Message::Save => editor.save(assets, console),
        Message::Revert => editor.revert(assets),
        Message::Preview => {
            let relative = editor.relative().to_owned();
            with_audio_preview(|preview| preview.play_path(assets, console, &relative));
        }
        Message::Stop => with_audio_preview(|preview| preview.stop()),
        Message::PreviewReference(reference) => {
            with_audio_preview(|preview| preview.play(assets, console, reference));
        }
        Message::Mute(muted) => with_audio_preview(|preview| preview.set_muted(*muted)),
        Message::Mode(index) => editor.set_mode(mode_at(*index)),
        Message::Value(field, Gesture::Changed(value)) => set_field(editor, *field, *value),
        Message::Value(..) => {}
        Message::PlayEntry(index) => {
            let path = editor.entry_path(assets, *index);
            if !path.is_empty() {
                with_audio_preview(|preview| preview.play_path(assets, console, &path));
            }
        }
        Message::MoveUp(index) => editor.move_up(*index),
        Message::Remove(index) => editor.remove(*index),
        Message::AddEntry => editor.add_entry(),
        Message::Drop(index, path) => {
            editor.drop_clip(assets, *index, path);
        }
    }
}

/// Writes an edited value into the resource.
fn set_field(editor: &mut AudioResourceEditor, field: Field, value: f64) {
    let value32 = value as f32;
    match field {
        Field::GainMinimum => editor.set_gain_minimum(value32),
        Field::GainMaximum => editor.set_gain_maximum(value32),
        Field::PitchMinimum => editor.set_pitch_minimum(value32),
        Field::PitchMaximum => editor.set_pitch_maximum(value32),
        Field::AvoidRecent => editor.set_avoid_recent(value as i32),
        Field::EntryWeight(index) => editor.set_entry_weight(index, value32),
        Field::EntryGain(index) => editor.set_entry_gain(index, value32),
    }
}

/// A drag value for a field of the resource.
fn value_box(
    handle: DragHandle,
    name: &'static str,
    index: u64,
    current: f32,
    range: ValueRange,
    field: Field,
) -> impl Element<AppMessage> + use<> {
    drag_value(
        FocusId::named(name).indexed(index),
        handle,
        f64::from(current),
    )
    .speed(0.01)
    .range(range)
    .on_gesture(move |gesture| wrap(Message::Value(field, gesture)))
}

/// The settings of the resource: selection mode, recent avoidance, gain and
/// pitch ranges.
fn settings(
    editor: &AudioResourceEditor,
    mode: ComboHandle,
    values: &States<voxel_gui::DragState>,
) -> impl Element<AppMessage> + use<> {
    let asset = editor.asset();
    let state = |name: &'static str| values.get(FocusId::named(name));
    let recent = drag_value(
        FocusId::named("audio.avoid"),
        state("audio.avoid"),
        f64::from(asset.avoid_recent),
    )
    .integer()
    .speed(1.0)
    .range(ValueRange::between(0.0, f64::from(AVOID_RECENT_MAXIMUM)))
    .on_gesture(|gesture| wrap(Message::Value(Field::AvoidRecent, gesture)));
    let gain = ValueRange::between(0.0, 4.0);
    let pitch = ValueRange::between(0.01, 8.0);
    property_table(vec![
        property_row(
            "Selection",
            combo::<AppMessage, _>(
                FocusId::named("audio.mode"),
                mode,
                MODE_LABELS.iter().map(|label| (*label).to_owned()),
                Some(mode_index(asset.mode)),
            )
            .on_select(|index| wrap(Message::Mode(index))),
        ),
        property_row("Avoid recent", recent),
        property_row(
            "Gain minimum",
            value_box(
                state("audio.gain_min"),
                "audio.gain_min",
                0,
                asset.gain.minimum,
                gain,
                Field::GainMinimum,
            ),
        ),
        property_row(
            "Gain maximum",
            value_box(
                state("audio.gain_max"),
                "audio.gain_max",
                0,
                asset.gain.maximum,
                gain,
                Field::GainMaximum,
            ),
        ),
        property_row(
            "Pitch minimum",
            value_box(
                state("audio.pitch_min"),
                "audio.pitch_min",
                0,
                asset.pitch.minimum,
                pitch,
                Field::PitchMinimum,
            ),
        ),
        property_row(
            "Pitch maximum",
            value_box(
                state("audio.pitch_max"),
                "audio.pitch_max",
                0,
                asset.pitch.maximum,
                pitch,
                Field::PitchMaximum,
            ),
        ),
    ])
}

/// Builds the panel.
pub fn view(state: &EditorState) -> View {
    let context = &state.context;
    let root = context.assets.root().to_path_buf();
    SHARED.with(|shared| {
        let shared = shared.borrow();
        let editor = &shared.editor;
        if editor.relative().is_empty() {
            let message = text(editor.placeholder().to_owned()).secondary();
            return Box::new(v_flex().p(8.0).child(message)) as View;
        }
        let mut column = v_flex().p(8.0).gap(6.0);
        let mut header = h_flex()
            .items_center()
            .gap(6.0)
            .child(text(editor.relative().to_owned()));
        if editor.dirty() {
            header = header.child(text("*").tone(voxel_gui::Tone::Warning));
        }
        column = column.child(header).child(
            h_flex()
                .gap(4.0)
                .child(button("Save").on_click(wrap(Message::Save)))
                .child(button("Revert").on_click(wrap(Message::Revert)))
                .child(button("Preview").on_click(wrap(Message::Preview)))
                .child(button("Stop").on_click(wrap(Message::Stop))),
        );
        column = column.child(settings(editor, shared.mode.clone(), &shared.values));
        column = column.child(separator_text("Entries"));
        let reader = IndexReader {
            index: context.assets.index(),
            root: &root,
        };
        for index in 0..editor.asset().entries.len() {
            column = column.child(entry_from(editor, &reader, &shared.values, index));
        }
        column = column.child(button("Add entry").on_click(wrap(Message::AddEntry)));
        for problem in editor.problems() {
            column = column.child(text(problem).tone(voxel_gui::Tone::Error));
        }
        Box::new(scroll_area(shared.scroll.clone(), column)) as View
    })
}

/// The read side of the project's assets, which is all a view needs.
struct IndexReader<'a> {
    /// The index of identities and paths.
    index: &'a voxel_project::AssetIndex,
    /// The asset root.
    root: &'a std::path::Path,
}

impl super::host::AudioAssets for IndexReader<'_> {
    /// The asset root.
    fn root(&self) -> &std::path::Path {
        self.root
    }

    /// No backups are written from a view.
    fn backup_directory(&self) -> Option<std::path::PathBuf> {
        None
    }

    /// The identity of the file at a path.
    fn asset_id(&self, relative: &str) -> Option<voxel_document::Guid> {
        let id = self.index.id_for(relative);
        id.valid().then_some(id)
    }

    /// The path of an identity.
    fn asset_path(&self, asset: voxel_document::Guid) -> Option<String> {
        let path = self.index.path_for(asset);
        (!path.is_empty()).then(|| path.to_owned())
    }

    /// The path a reference names.
    fn resolve(&self, reference: &voxel_document::AssetReference) -> String {
        self.asset_path(reference.asset)
            .unwrap_or_else(|| reference.last_known_path.clone())
    }

    /// A view loads nothing.
    fn audio_resource(&mut self, _relative: &str) -> Result<voxel_document::AudioResource, String> {
        Err("Not available while drawing".to_owned())
    }

    /// A view loads nothing.
    fn audio_clip(&mut self, _relative: &str) -> Result<super::host::PreviewClip, String> {
        Err("Not available while drawing".to_owned())
    }

    /// A view saves nothing.
    fn saved(&mut self, _relative: &str) {}
}

/// Builds an entry over any reader of the assets.
fn entry_from(
    editor: &AudioResourceEditor,
    assets: &dyn super::host::AudioAssets,
    values: &States<voxel_gui::DragState>,
    index: usize,
) -> impl Element<AppMessage> + use<> {
    let path = editor.entry_path(assets, index);
    let label = editor.entry_label(assets, index);
    let (weight, gain) = editor
        .asset()
        .entries
        .get(index)
        .map_or((1.0, 1.0), |entry| (entry.weight, entry.gain));
    let key = index as u64;
    let name = |base: &'static str| values.get(FocusId::named(base).indexed(key));
    v_flex()
        .gap(3.0)
        .child(div().p(3.0).child(text(label)).drop_target::<Dragged>(
            |dragged| matches!(dragged, Dragged::Asset(_)),
            move |dragged, _| match dragged {
                Dragged::Asset(path) => wrap(Message::Drop(index, path.clone())),
                Dragged::Nodes(_) => AppMessage::Noop,
            },
        ))
        .child(property_table(vec![
            property_row(
                "Weight",
                value_box(
                    name("audio.weight"),
                    "audio.weight",
                    key,
                    weight,
                    ValueRange::between(0.0, 100.0),
                    Field::EntryWeight(index),
                ),
            ),
            property_row(
                "Gain",
                value_box(
                    name("audio.entry_gain"),
                    "audio.entry_gain",
                    key,
                    gain,
                    ValueRange::between(0.0, 4.0),
                    Field::EntryGain(index),
                ),
            ),
        ]))
        .child(
            h_flex()
                .gap(4.0)
                .maybe_child(
                    (!path.is_empty())
                        .then(|| button("Play").on_click(wrap(Message::PlayEntry(index)))),
                )
                .maybe_child(
                    (index > 0).then(|| button("Move up").on_click(wrap(Message::MoveUp(index)))),
                )
                .child(button("Remove").on_click(wrap(Message::Remove(index)))),
        )
        .child(separator())
}

/// The panel as the registry lists it.
pub fn panel_entry() -> PanelEntry {
    PanelEntry::new(
        PANEL,
        "Audio Resource",
        voxel_gui::icons::SCRIPT,
        Slot::Bottom,
        view,
    )
    .with_update(update)
    .with_visibility(
        |_| with_editor(|editor| editor.visible()),
        |_, shown| with_editor(|editor| editor.set_visible(shown)),
    )
}

/// The selection mode shown for the resource, for tests.
pub fn shown_mode() -> SelectionMode {
    with_editor(|editor| editor.asset().mode)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::subsystems::audio::preview::fixtures::{FakeAssets, Recorder};
    use crate::testing::ScratchDirectory;

    /// Messages edit the resource, and saving writes it and tells the assets.
    #[test]
    fn messages_edit_and_save() {
        let directory = ScratchDirectory::new("audio_panel");
        let mut assets = FakeAssets::new(directory.path());
        let clip = assets.add("audio/step.wav");
        let mut console = Recorder::default();
        let mut editor = AudioResourceEditor::default();
        apply(&mut editor, &mut assets, &mut console, &Message::AddEntry);
        apply(&mut editor, &mut assets, &mut console, &Message::AddEntry);
        apply(&mut editor, &mut assets, &mut console, &Message::Mode(1));
        assert_eq!(editor.asset().mode, SelectionMode::Shuffle);
        apply(
            &mut editor,
            &mut assets,
            &mut console,
            &Message::Value(Field::GainMinimum, Gesture::Changed(2.0)),
        );
        assert_eq!(editor.asset().gain.maximum, 2.0);
        apply(
            &mut editor,
            &mut assets,
            &mut console,
            &Message::Value(Field::EntryWeight(1), Gesture::Changed(3.0)),
        );
        apply(
            &mut editor,
            &mut assets,
            &mut console,
            &Message::Value(Field::EntryWeight(1), Gesture::Started),
        );
        assert_eq!(editor.asset().entries[1].weight, 3.0);
        apply(
            &mut editor,
            &mut assets,
            &mut console,
            &Message::Drop(0, "audio/step.wav".to_owned()),
        );
        assert_eq!(editor.asset().entries[0].clip.asset, clip);
        apply(&mut editor, &mut assets, &mut console, &Message::MoveUp(1));
        assert_eq!(editor.asset().entries[0].weight, 3.0);
        apply(&mut editor, &mut assets, &mut console, &Message::Remove(1));
        assert_eq!(editor.asset().entries.len(), 1);
        assert!(editor.dirty());
    }

    /// The panel entry lists the panel hidden until a resource is requested.
    #[test]
    fn panel_is_hidden_until_requested() {
        let entry = panel_entry();
        let settings = crate::app::settings::UserSettings::default();
        with_editor(|editor| editor.set_visible(false));
        assert!(!(entry.visible)(&settings));
        with_editor(|editor| editor.set_visible(true));
        assert!((entry.visible)(&settings));
        with_editor(|editor| editor.set_visible(false));
    }

    /// A loaded resource paints its settings and entries, and an empty panel
    /// paints the hint.
    #[test]
    fn the_panel_paints_a_resource() {
        use std::time::Duration;
        use voxel_gui::{Gui, Size, Theme};

        let directory = ScratchDirectory::new("audio_panel_view");
        let mut assets = FakeAssets::new(directory.path());
        assets.add("audio/step.wav");
        let mut console = Recorder::default();
        let mut editor = AudioResourceEditor::default();
        apply(&mut editor, &mut assets, &mut console, &Message::AddEntry);
        apply(
            &mut editor,
            &mut assets,
            &mut console,
            &Message::Drop(0, "audio/step.wav".to_owned()),
        );
        let path = directory.path().join("steps.audio");
        let saved = super::super::resource::save_audio_resource(editor.asset(), &path, None);
        assert!(saved.is_ok());
        let state = EditorState::new(
            crate::app::context::EditorContext::default(),
            Theme::default(),
        );
        let mut gui = Gui::<AppMessage>::new(Theme::default());
        gui.set_time(Duration::ZERO);
        with_editor(|shared| *shared = AudioResourceEditor::default());
        gui.frame(Size::new(400.0, 600.0), 1.0, |_| view(&state));
        let hint = gui.draw_output().vertices.len();
        with_editor(|shared| shared.load(&assets, "steps.audio"));
        gui.frame(Size::new(400.0, 600.0), 1.0, |_| view(&state));
        assert!(gui.draw_output().vertices.len() > hint);
        with_editor(|shared| *shared = AudioResourceEditor::default());
    }
}
