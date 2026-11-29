//! The dialogs of the shell: the unsaved changes prompt, the user settings and
//! the project settings, and the state they keep between frames. The Publish
//! dialog is in `publish`.

use voxel_gui::{
    ComboHandle, FieldHandle, FocusId, Interactive, MenuHandle, Placement, Popup, Rgba,
    ScrollHandle, TabsHandle, Theme, button, check_row, combo, combo_state, dialog, div, field,
    field_state, h_flex, menu_state, scroll_area, scroll_state, tabs_state, text, v_flex,
};
use voxel_gui::{Styled, Tone};

use super::message::Message;
use super::publish::PublishState;
use super::settings::{AccentColor, UserSettings};
use super::state::EditorState;
use super::theme::{FONT_CHOICES, SCALE_CHOICES, font_label, scale_label};

/// The width of the settings and project dialogs.
const DIALOG_WIDTH: f32 = 420.0;
/// The width of the label column of a form row.
const LABEL_WIDTH: f32 = 130.0;
/// The height of the scrolled body of the settings dialog.
const SETTINGS_HEIGHT: f32 = 440.0;
/// The dim of the window behind a modal dialog.
const SCRIM: Rgba = Rgba::new(0.0, 0.0, 0.0, 0.5);

/// What a prompt about unsaved changes is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prompt {
    /// Closing the document at an index.
    CloseDocument(usize),
    /// Leaving the editor.
    Quit,
}

/// How the user answered a prompt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PromptAnswer {
    /// Save, then go on.
    Save,
    /// Go on without saving.
    Discard,
    /// Do not go on.
    Cancel,
}

/// A boolean user setting the settings dialog toggles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingFlag {
    /// Whether a launched game writes a profile capture.
    ProfileGame,
    /// Whether the viewport draws its grid.
    ShowGrid,
    /// Whether the viewport draws gizmos.
    ShowGizmos,
    /// Whether the viewport previews the document's lighting.
    SceneLighting,
    /// Whether the interface canvas draws rulers.
    UiRulers,
    /// Whether the interface canvas draws a grid.
    UiGrid,
    /// Whether interface edits snap to the grid.
    UiSnap,
}

impl SettingFlag {
    /// The value of the flag in the settings.
    pub const fn get(self, settings: &UserSettings) -> bool {
        match self {
            Self::ProfileGame => settings.profile_game,
            Self::ShowGrid => settings.show_grid,
            Self::ShowGizmos => settings.show_gizmos,
            Self::SceneLighting => settings.scene_lighting,
            Self::UiRulers => settings.ui_rulers,
            Self::UiGrid => settings.ui_grid,
            Self::UiSnap => settings.ui_snap,
        }
    }

    /// Stores the flag in the settings.
    pub const fn set(self, settings: &mut UserSettings, value: bool) {
        match self {
            Self::ProfileGame => settings.profile_game = value,
            Self::ShowGrid => settings.show_grid = value,
            Self::ShowGizmos => settings.show_gizmos = value,
            Self::SceneLighting => settings.scene_lighting = value,
            Self::UiRulers => settings.ui_rulers = value,
            Self::UiGrid => settings.ui_grid = value,
            Self::UiSnap => settings.ui_snap = value,
        }
    }

    /// The words next to the check box.
    pub const fn label(self) -> &'static str {
        match self {
            Self::ProfileGame => "Profile the game when it runs",
            Self::ShowGrid => "Ground grid",
            Self::ShowGizmos => "Gizmos",
            Self::SceneLighting => "Light the preview with the scene",
            Self::UiRulers => "Interface rulers",
            Self::UiGrid => "Interface grid",
            Self::UiSnap => "Snap interface edits to the grid",
        }
    }

    /// Every flag in the order the dialog lists them.
    pub const ALL: [Self; 7] = [
        Self::ProfileGame,
        Self::ShowGrid,
        Self::ShowGizmos,
        Self::SceneLighting,
        Self::UiRulers,
        Self::UiGrid,
        Self::UiSnap,
    ];
}

/// A change made in the settings dialog.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SettingsMessage {
    /// The display scale; zero follows the display.
    Scale(f32),
    /// The font size in points.
    Font(f32),
    /// The accent colour.
    Accent(AccentColor),
    /// A boolean setting.
    Flag(SettingFlag, bool),
}

impl SettingsMessage {
    /// Applies the change to the settings.
    pub const fn apply(self, settings: &mut UserSettings) {
        match self {
            Self::Scale(scale) => settings.display_scale = scale,
            Self::Font(size) => settings.font_size = size,
            Self::Accent(accent) => settings.accent = accent,
            Self::Flag(flag, value) => flag.set(settings, value),
        }
    }
}

/// What the shell keeps between frames: the menu bar, the document tabs, the
/// open dialogs and the controls inside them.
pub struct ShellState {
    /// The open state of the menu bar.
    pub menu: MenuHandle,
    /// The scroll state of the document tabs.
    pub document_tabs: TabsHandle,
    /// The scroll state of the settings dialog.
    pub settings_scroll: ScrollHandle,
    /// The prompt about unsaved changes, while one is shown.
    pub prompt: Option<Prompt>,
    /// Whether the settings dialog is shown.
    pub settings_open: bool,
    /// Whether the project settings dialog is shown.
    pub project_open: bool,
    /// The display scale choice.
    pub scale_combo: ComboHandle,
    /// The font size choice.
    pub font_combo: ComboHandle,
    /// The accent choice.
    pub accent_combo: ComboHandle,
    /// The game executable being edited.
    pub executable_field: FieldHandle,
    /// The startup scene being edited.
    pub startup_field: FieldHandle,
    /// The Publish dialog.
    pub publish: PublishState,
}

impl Default for ShellState {
    /// A shell with nothing open.
    fn default() -> Self {
        Self {
            menu: menu_state(),
            document_tabs: tabs_state(),
            settings_scroll: scroll_state(),
            prompt: None,
            settings_open: false,
            project_open: false,
            scale_combo: combo_state(),
            font_combo: combo_state(),
            accent_combo: combo_state(),
            executable_field: field_state("", false),
            startup_field: field_state("", false),
            publish: PublishState::default(),
        }
    }
}

impl ShellState {
    /// Whether a modal dialog is open, which keeps the shortcuts from acting on
    /// the document behind it.
    pub fn modal_open(&self) -> bool {
        self.prompt.is_some() || self.settings_open || self.project_open || self.publish.open
    }

    /// Fills the project fields with the project's values.
    pub fn load_project_fields(&self, executable: &str, startup: &str) {
        for (handle, value) in [
            (&self.executable_field, executable),
            (&self.startup_field, startup),
        ] {
            let mut state = handle.borrow_mut();
            state.edit.set_text(value);
            state.modified = false;
        }
    }

    /// The game executable and startup scene as typed.
    pub fn project_fields(&self) -> (String, String) {
        (
            self.executable_field.borrow().edit.text().trim().to_owned(),
            self.startup_field.borrow().edit.text().trim().to_owned(),
        )
    }
}

/// The words of the prompt: what is unsaved.
pub fn prompt_lines(state: &EditorState, prompt: Prompt) -> (String, Vec<String>) {
    let documents = state.context.documents.documents();
    match prompt {
        Prompt::CloseDocument(index) => {
            let name = documents
                .get(index)
                .map_or_else(String::new, |document| document.title());
            (
                "Unsaved changes".to_owned(),
                vec![format!("{name} has changes that are not saved.")],
            )
        }
        Prompt::Quit => {
            let names: Vec<String> = documents
                .iter()
                .filter(|document| document.modified())
                .map(|document| document.title())
                .collect();
            let mut lines = vec!["These documents have changes that are not saved:".to_owned()];
            lines.extend(names.into_iter().map(|name| format!("  {name}")));
            ("Quit with unsaved changes".to_owned(), lines)
        }
    }
}

/// The prompt about unsaved changes as a popup, when one is due.
pub fn prompt_popup(state: &EditorState) -> Option<Popup<Message>> {
    let prompt = state.shell.prompt?;
    let (title, lines) = prompt_lines(state, prompt);
    let mut dialog = dialog(
        title,
        Message::Prompt(PromptAnswer::Save),
        Message::Prompt(PromptAnswer::Cancel),
    )
    .confirm_label("Save")
    .alternative("Discard", Message::Prompt(PromptAnswer::Discard))
    .width(380.0);
    for line in lines {
        dialog = dialog.line(line);
    }
    Some(dialog.build(&state.theme))
}

/// A modal box with a title, a body and a row of buttons.
pub(super) fn modal_box(
    theme: &Theme,
    title: &str,
    body: impl voxel_gui::IntoElement<Message>,
    close: Message,
    buttons: Vec<Box<dyn voxel_gui::Element<Message>>>,
) -> Popup<Message> {
    let palette = theme.palette;
    let mut row = h_flex::<Message>().gap(8.0).justify_end();
    for element in buttons {
        row = row.child(element);
    }
    let content = v_flex::<Message>()
        .w(DIALOG_WIDTH)
        .p(12.0)
        .gap(8.0)
        .bg(palette.panel_background)
        .border(theme.metrics.border, palette.border)
        .rounded(theme.metrics.radius + 2.0)
        .child(text(title.to_owned()).large())
        .child(div().w_full().h(1.0).bg(palette.border))
        .child(body)
        .child(div().w_full().h(1.0).bg(palette.border))
        .child(row);
    Popup::new(Placement::Center, content)
        .on_dismiss(close)
        .scrim(SCRIM)
        .ignore_press_in(voxel_gui::Rect::from_xywh(-1.0e6, -1.0e6, 2.0e6, 2.0e6))
}

/// A form row: a label and the control after it.
pub(super) fn form_row(
    label: &str,
    control: impl voxel_gui::IntoElement<Message>,
) -> impl voxel_gui::Element<Message> {
    h_flex::<Message>()
        .items_center()
        .gap(8.0)
        .child(text(label.to_owned()).secondary().w(LABEL_WIDTH))
        .child(div().grow().child(control))
}

/// The position of the value closest to `wanted` among the choices.
fn nearest(choices: &[f32], wanted: f32) -> usize {
    choices
        .iter()
        .enumerate()
        .min_by(|a, b| (a.1 - wanted).abs().total_cmp(&(b.1 - wanted).abs()))
        .map_or(0, |(index, _)| index)
}

/// The settings dialog as a popup, when it is open.
pub fn settings_popup(state: &EditorState) -> Option<Popup<Message>> {
    if !state.shell.settings_open {
        return None;
    }
    let settings = &state.context.settings;
    let shell = &state.shell;
    let scales: Vec<String> = SCALE_CHOICES
        .iter()
        .map(|scale| scale_label(*scale))
        .collect();
    let fonts: Vec<String> = FONT_CHOICES.iter().map(|size| font_label(*size)).collect();
    let accents = ["Amber", "Blue"];
    let accent_index = usize::from(settings.accent == AccentColor::Blue);
    let mut body = v_flex::<Message>().gap(6.0);
    body = body
        .child(form_row(
            "Display scale",
            combo::<Message, _>(
                FocusId::named("settings.scale"),
                shell.scale_combo.clone(),
                scales,
                Some(nearest(&SCALE_CHOICES, settings.display_scale)),
            )
            .on_select(|index| {
                Message::Settings(SettingsMessage::Scale(
                    SCALE_CHOICES.get(index).copied().unwrap_or(0.0),
                ))
            }),
        ))
        .child(form_row(
            "Font size",
            combo::<Message, _>(
                FocusId::named("settings.font"),
                shell.font_combo.clone(),
                fonts,
                Some(nearest(&FONT_CHOICES, settings.font_size)),
            )
            .on_select(|index| {
                Message::Settings(SettingsMessage::Font(
                    FONT_CHOICES.get(index).copied().unwrap_or(15.0),
                ))
            }),
        ))
        .child(form_row(
            "Accent",
            combo::<Message, _>(
                FocusId::named("settings.accent"),
                shell.accent_combo.clone(),
                accents,
                Some(accent_index),
            )
            .on_select(|index| {
                Message::Settings(SettingsMessage::Accent(if index == 1 {
                    AccentColor::Blue
                } else {
                    AccentColor::Amber
                }))
            }),
        ))
        .child(div().h(4.0));
    for flag in SettingFlag::ALL {
        body = body.child(
            check_row::<Message>(flag.label(), flag.get(settings))
                .on_toggle(move |value| Message::Settings(SettingsMessage::Flag(flag, value))),
        );
    }
    body = body.child(
        check_row::<Message>(
            "Accept attached command line sessions",
            settings.allow_attach,
        )
        .on_toggle(Message::SetAllowAttach),
    );
    body = body.child(div().h(4.0)).child(text("Panels").secondary());
    for entry in state.panels.listed() {
        let id = entry.id;
        body = body.child(
            check_row::<Message>(entry.title, state.dock.is_visible(&id.into()))
                .on_toggle(move |visible| Message::SetPanelVisible { panel: id, visible }),
        );
    }
    let done = button::<Message>("Done")
        .primary()
        .w(110.0)
        .on_click(Message::ShowSettings(false));
    let body = div()
        .h(SETTINGS_HEIGHT)
        .child(scroll_area::<Message>(shell.settings_scroll.clone(), body));
    Some(modal_box(
        &state.theme,
        "Settings",
        body,
        Message::ShowSettings(false),
        vec![Box::new(done)],
    ))
}

/// The project settings dialog as a popup, when it is open.
pub fn project_popup(state: &EditorState) -> Option<Popup<Message>> {
    if !state.shell.project_open {
        return None;
    }
    let shell = &state.shell;
    let context = &state.context;
    let schema = match (&context.schema, context.schema_stale) {
        (Some(schema), true) => format!("Schema {} (stale)", schema.build_id),
        (Some(schema), false) => format!("Schema {}", schema.build_id),
        (None, _) => "No game schema".to_owned(),
    };
    let body = v_flex::<Message>()
        .gap(6.0)
        .child(form_row(
            "Project",
            text(context.project.name.clone()).tone(Tone::Primary),
        ))
        .child(form_row(
            "Game",
            field::<Message>(
                FocusId::named("project.game"),
                shell.executable_field.clone(),
            )
            .placeholder("build/game"),
        ))
        .child(form_row(
            "Startup scene",
            field::<Message>(FocusId::named("project.scene"), shell.startup_field.clone())
                .placeholder("scenes/main.scene"),
        ))
        .child(text(schema).small().secondary());
    let apply = button::<Message>("Apply")
        .primary()
        .w(110.0)
        .on_click(Message::ApplyProjectSettings);
    let cancel = button::<Message>("Cancel")
        .w(110.0)
        .on_click(Message::ShowProjectSettings(false));
    Some(modal_box(
        &state.theme,
        "Project Settings",
        body,
        Message::ShowProjectSettings(false),
        vec![Box::new(cancel), Box::new(apply)],
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each flag reads and writes its own setting.
    #[test]
    fn flags_round_trip() {
        let mut settings = UserSettings::default();
        for flag in SettingFlag::ALL {
            let before = flag.get(&settings);
            flag.set(&mut settings, !before);
            assert_eq!(flag.get(&settings), !before, "{flag:?}");
            flag.set(&mut settings, before);
        }
        assert_eq!(settings, UserSettings::default());
    }

    /// Settings messages change the one field they name.
    #[test]
    fn messages_change_one_field() {
        let mut settings = UserSettings::default();
        SettingsMessage::Scale(1.5).apply(&mut settings);
        SettingsMessage::Font(18.0).apply(&mut settings);
        SettingsMessage::Accent(AccentColor::Blue).apply(&mut settings);
        SettingsMessage::Flag(SettingFlag::ShowGrid, false).apply(&mut settings);
        assert!((settings.display_scale - 1.5).abs() < 1e-6);
        assert!((settings.font_size - 18.0).abs() < 1e-6);
        assert_eq!(settings.accent, AccentColor::Blue);
        assert!(!settings.show_grid);
        assert!(settings.show_gizmos);
    }

    /// The nearest choice is found for a stored value between choices.
    #[test]
    fn nearest_picks_the_closest_choice() {
        assert_eq!(nearest(&SCALE_CHOICES, 0.0), 0);
        assert_eq!(nearest(&SCALE_CHOICES, 1.3), 2);
        assert_eq!(nearest(&FONT_CHOICES, 15.0), 3);
    }

    /// Any open dialog counts as modal.
    #[test]
    fn dialogs_are_modal() {
        let mut shell = ShellState::default();
        assert!(!shell.modal_open());
        shell.settings_open = true;
        assert!(shell.modal_open());
        shell.settings_open = false;
        shell.prompt = Some(Prompt::Quit);
        assert!(shell.modal_open());
        shell.prompt = None;
        shell.project_open = true;
        assert!(shell.modal_open());
    }

    /// The project fields load and read back trimmed.
    #[test]
    fn project_fields_round_trip() {
        let shell = ShellState::default();
        shell.load_project_fields("build/game", "scenes/main.scene");
        assert_eq!(
            shell.project_fields(),
            ("build/game".to_owned(), "scenes/main.scene".to_owned())
        );
    }
}
