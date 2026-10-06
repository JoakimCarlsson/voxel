//! Dialogs: a titled box over the window with lines of text, an optional text
//! field that is validated as it is typed, an error line and the confirm and
//! cancel buttons.
//!
//! A [`Dialog`] is built from the application's state each frame and turned
//! into a [`Popup`] with [`Dialog::build`]; the application keeps the field's
//! text in a [`FieldHandle`] and decides when to stop building the dialog.
//! Enter confirms when the text is valid, Escape cancels, the confirm button is
//! dim while the text is not valid, and a modal dialog dims the window behind
//! it and swallows every press outside it, so only the buttons and Escape
//! close it.

use std::rc::Rc;

use crate::behavior::Interactive;
use crate::color::Rgba;
use crate::div::{div, h_flex, v_flex};
use crate::field::{FieldHandle, field};
use crate::geometry::{Point, Rect};
use crate::input::{FocusId, KeyEvent, PhysicalKey, Response};
use crate::label::{Tone, text};
use crate::popup::{Placement, Popup};
use crate::style::Styled;
use crate::theme::Theme;
use crate::widgets::button;

/// The name a dialog without a field takes keyboard focus under.
const DIALOG_FOCUS: FocusId = FocusId::named("voxel_gui.dialog");
/// The width of a dialog button.
const BUTTON_WIDTH: f32 = 110.0;
/// A rectangle no press is outside of.
const EVERYWHERE: Rect = Rect::from_xywh(-1.0e6, -1.0e6, 2.0e6, 2.0e6);

/// A line of text in a dialog.
struct Line {
    /// The words.
    content: String,
    /// The colour of the words.
    tone: Tone,
}

/// The text field of a dialog.
struct DialogField {
    /// The focus name.
    id: FocusId,
    /// The text, kept by the application.
    state: FieldHandle,
    /// What the field says while empty.
    placeholder: Option<String>,
}

/// A callback judging the typed text: an error, or none when it is valid.
type Validate = Rc<dyn Fn(&str) -> Option<String>>;
/// A callback making a line from the typed text.
type Describe = Rc<dyn Fn(&str) -> String>;

/// A dialog over the window.
pub struct Dialog<M> {
    /// The title.
    title: String,
    /// The lines of text above the field.
    lines: Vec<Line>,
    /// The text field.
    field: Option<DialogField>,
    /// Judges the typed text.
    validate: Option<Validate>,
    /// A line under the field made from the typed text.
    hint: Option<Describe>,
    /// An error from outside, such as a failed attempt to confirm.
    error: Option<String>,
    /// The words on the confirm button.
    confirm_label: String,
    /// The words on the cancel button.
    cancel_label: String,
    /// What confirming sends.
    confirm: M,
    /// What cancelling sends.
    cancel: M,
    /// A third choice between cancelling and confirming, such as discarding.
    alternative: Option<(String, M)>,
    /// The width of the dialog.
    width: f32,
    /// Where it goes.
    placement: Placement,
    /// Whether the window behind it is dimmed and blocked.
    modal: bool,
}

/// A modal dialog in the middle of the window with OK and Cancel.
pub fn dialog<M>(title: impl Into<String>, confirm: M, cancel: M) -> Dialog<M> {
    Dialog {
        title: title.into(),
        lines: Vec::new(),
        field: None,
        validate: None,
        hint: None,
        error: None,
        confirm_label: "OK".to_owned(),
        cancel_label: "Cancel".to_owned(),
        confirm,
        cancel,
        alternative: None,
        width: 340.0,
        placement: Placement::Center,
        modal: true,
    }
}

impl<M> Dialog<M> {
    /// Adds a line of ordinary text.
    pub fn line(mut self, content: impl Into<String>) -> Self {
        self.lines.push(Line {
            content: content.into(),
            tone: Tone::Primary,
        });
        self
    }

    /// Adds a line of secondary text.
    pub fn note(mut self, content: impl Into<String>) -> Self {
        self.lines.push(Line {
            content: content.into(),
            tone: Tone::Secondary,
        });
        self
    }

    /// Adds a text field editing `state`, focused when the dialog appears.
    pub fn field(mut self, id: FocusId, state: FieldHandle) -> Self {
        self.field = Some(DialogField {
            id,
            state,
            placeholder: None,
        });
        self
    }

    /// Says what the empty field is for.
    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        if let Some(field) = &mut self.field {
            field.placeholder = Some(placeholder.into());
        }
        self
    }

    /// Judges the text as it is typed: an error text, or none when it is
    /// valid. An invalid text disables the confirm button and Enter, and its
    /// error is shown once something is typed.
    pub fn validate(mut self, judge: impl Fn(&str) -> Option<String> + 'static) -> Self {
        self.validate = Some(Rc::new(judge));
        self
    }

    /// Shows a secondary line under the field made from the typed text.
    pub fn hint(mut self, describe: impl Fn(&str) -> String + 'static) -> Self {
        self.hint = Some(Rc::new(describe));
        self
    }

    /// Shows an error that came from outside the dialog.
    pub fn error(mut self, error: Option<String>) -> Self {
        self.error = error;
        self
    }

    /// Names the confirm button.
    pub fn confirm_label(mut self, label: impl Into<String>) -> Self {
        self.confirm_label = label.into();
        self
    }

    /// Names the cancel button.
    pub fn cancel_label(mut self, label: impl Into<String>) -> Self {
        self.cancel_label = label.into();
        self
    }

    /// Adds a button between cancel and confirm that sends `message`.
    pub fn alternative(mut self, label: impl Into<String>, message: M) -> Self {
        self.alternative = Some((label.into(), message));
        self
    }

    /// Sets the width of the dialog.
    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    /// Puts the dialog at a point instead of the middle of the window.
    pub fn at(mut self, point: Point) -> Self {
        self.placement = Placement::At(point);
        self
    }

    /// Puts the dialog somewhere.
    pub fn placed(mut self, placement: Placement) -> Self {
        self.placement = placement;
        self
    }

    /// Leaves the window behind usable; a press outside cancels.
    pub fn non_modal(mut self) -> Self {
        self.modal = false;
        self
    }

    /// The text typed so far.
    fn typed(&self) -> String {
        self.field
            .as_ref()
            .map(|field| field.state.borrow().edit.text().to_owned())
            .unwrap_or_default()
    }
}

/// What judging the typed text found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Verdict {
    /// The error to show, if there is one to show.
    pub shown: Option<String>,
    /// Whether the dialog may be confirmed.
    pub valid: bool,
}

impl<M> Dialog<M> {
    /// Judges the dialog as it stands: an outside error is always shown, a
    /// validation error once there is text, and either blocks confirming.
    pub fn verdict(&self) -> Verdict {
        let typed = self.typed();
        let judged = self.validate.as_ref().and_then(|judge| judge(&typed));
        let shown = self
            .error
            .clone()
            .or_else(|| judged.clone().filter(|_| !typed.is_empty()));
        Verdict {
            valid: judged.is_none(),
            shown,
        }
    }
}

impl<M: Clone + 'static> Dialog<M> {
    /// The dialog as a popup to put in the tree.
    pub fn build(self, theme: &Theme) -> Popup<M> {
        let palette = theme.palette;
        let verdict = self.verdict();
        let typed = self.typed();
        let confirm = self.confirm.clone();
        let cancel = self.cancel.clone();
        let mut body = v_flex::<M>()
            .w(self.width)
            .p(12.0)
            .gap(8.0)
            .bg(palette.panel_background)
            .border(theme.metrics.border, palette.border)
            .rounded(theme.metrics.radius + 2.0)
            .child(text(self.title.clone()).large())
            .child(div().w_full().h(1.0).bg(palette.border));
        for line in &self.lines {
            body = body.child(text(line.content.clone()).tone(line.tone).wrap());
        }
        let has_field = self.field.is_some();
        if let Some(entry) = &self.field {
            let mut input = field::<M>(entry.id, entry.state.clone()).autofocus();
            if let Some(placeholder) = &entry.placeholder {
                input = input.placeholder(placeholder.clone());
            }
            if verdict.valid {
                let confirm = confirm.clone();
                input = input.on_commit(move |_| confirm.clone());
            }
            body = body.child(input);
        }
        if let Some(describe) = &self.hint {
            body = body.child(text(describe(&typed)).small().secondary());
        }
        if let Some(error) = &verdict.shown {
            body = body.child(text(error.clone()).tone(Tone::Error).wrap());
        }
        let ok = button::<M>(self.confirm_label.clone())
            .primary()
            .w(BUTTON_WIDTH)
            .disabled(!verdict.valid)
            .on_click(confirm.clone());
        let no = button::<M>(self.cancel_label.clone())
            .w(BUTTON_WIDTH)
            .on_click(cancel.clone());
        let other = self.alternative.as_ref().map(|(label, message)| {
            button::<M>(label.clone())
                .w(BUTTON_WIDTH)
                .on_click(message.clone())
        });
        body = body.child(div().w_full().h(1.0).bg(palette.border)).child(
            h_flex()
                .gap(8.0)
                .justify_end()
                .child(no)
                .maybe_child(other)
                .child(ok),
        );
        if !has_field {
            let valid = verdict.valid;
            let on_enter = confirm.clone();
            body = body
                .focusable(DIALOG_FOCUS)
                .autofocus()
                .on_key(move |key: &KeyEvent| {
                    let enter = matches!(key.key, PhysicalKey::Enter | PhysicalKey::KeypadEnter);
                    if key.pressed && enter && valid {
                        Response::Message(on_enter.clone())
                    } else {
                        Response::Ignored
                    }
                });
        }
        let mut popup = Popup::new(self.placement, body).on_dismiss(cancel);
        if self.modal {
            popup = popup
                .scrim(Rgba::new(0.0, 0.0, 0.0, 0.5))
                .ignore_press_in(EVERYWHERE);
        }
        popup
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::field::field_state;

    /// A dialog with a field that must be a lowercase word.
    fn named(text: &str) -> Dialog<u8> {
        dialog("Rename", 1_u8, 2_u8)
            .field(FocusId::named("name"), field_state(text, false))
            .validate(|typed| {
                if typed.chars().all(|c| c.is_ascii_lowercase()) {
                    None
                } else {
                    Some(format!("{typed:?} is not a lowercase word"))
                }
            })
    }

    /// Valid text confirms and shows no error.
    #[test]
    fn valid_text_confirms() {
        let verdict = named("scene").verdict();
        assert!(verdict.valid);
        assert_eq!(verdict.shown, None);
    }

    /// Invalid text blocks confirming and its error is shown.
    #[test]
    fn invalid_text_shows_its_error() {
        let verdict = named("Scene 1").verdict();
        assert!(!verdict.valid);
        assert_eq!(
            verdict.shown.as_deref(),
            Some("\"Scene 1\" is not a lowercase word")
        );
    }

    /// An empty field that fails validation blocks confirming without nagging.
    #[test]
    fn empty_invalid_text_is_quiet() {
        let dialog = dialog("Name", 1_u8, 2_u8)
            .field(FocusId::named("name"), field_state("", false))
            .validate(|typed| typed.is_empty().then(|| "enter a name".to_owned()));
        let verdict = dialog.verdict();
        assert!(!verdict.valid);
        assert_eq!(verdict.shown, None);
    }

    /// An error from outside is shown even when the text is valid, and does
    /// not stop another attempt.
    #[test]
    fn outside_error_is_shown() {
        let verdict = named("scene")
            .error(Some("already exists".to_owned()))
            .verdict();
        assert!(verdict.valid);
        assert_eq!(verdict.shown.as_deref(), Some("already exists"));
    }
}
