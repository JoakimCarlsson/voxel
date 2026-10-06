//! The console panel: the log of the editor, the game and the builds.
//!
//! A toolbar with Clear, Copy and the Play, Stop or Cancel Build button, then
//! the line count or the progress of the running build, over a virtualised,
//! selectable log that follows new lines while it is scrolled to the bottom.

use std::cell::RefCell;

use voxel_gui::{
    Element, FocusId, Interactive, LogHandle, LogLine, Palette, Rgba, Styled, Tone, button, h_flex,
    log_state, log_view, progress_bar, spinner, text, v_flex,
};

use super::registry::View;
use crate::app::actions::{EditorAction, action_label};
use crate::app::console_log::{ConsoleLog, LogLevel};
use crate::app::message::Message as AppMessage;
use crate::app::state::EditorState;

/// The name of the log view for keyboard focus.
const LOG_FOCUS: FocusId = FocusId::named("console log");
/// The radius of the busy spinner of a running build.
const SPINNER_RADIUS: f32 = 7.0;
/// The width of the progress bar of a running build.
const PROGRESS_WIDTH: f32 = 160.0;

thread_local! {
    /// The selection and scroll of the log, kept across rebuilds of the panel.
    static LOG: RefCell<Option<LogHandle>> = const { RefCell::new(None) };
}

/// The state of the log view, created on first use.
fn log_handle() -> LogHandle {
    LOG.with(|cell| cell.borrow_mut().get_or_insert_with(log_state).clone())
}

/// A message of the console.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    /// Empties the log.
    Clear,
    /// Copies the selection, or the whole log when nothing is selected.
    Copy,
    /// Stops the running build.
    CancelBuild,
}

/// The application message that carries a console message.
fn wrap(message: Message) -> AppMessage {
    AppMessage::Panel(super::Message::Console(message))
}

/// The text of each line of the log.
fn lines_text(log: &ConsoleLog) -> Vec<String> {
    log.lines().iter().map(|line| line.text.clone()).collect()
}

/// The text a copy puts on the clipboard: the selection, else the whole log.
pub fn copy_text(log: &ConsoleLog, handle: &LogHandle) -> String {
    let lines = lines_text(log);
    handle.borrow().copy_text(lines.len(), &|row| {
        lines.get(row).cloned().unwrap_or_default()
    })
}

/// Applies a console message.
pub fn update(state: &mut EditorState, message: Message) {
    match message {
        Message::Clear => {
            log_handle().borrow_mut().clear_selection();
            state.context.console.clear();
        }
        Message::Copy => {
            let text = copy_text(&state.context.console, &log_handle());
            let _ = voxel_window::set_clipboard_text(&text);
        }
        Message::CancelBuild => {
            let context = &mut state.context;
            context.builder.cancel(&mut context.console);
        }
    }
}

/// The colour a line of a level is written in.
pub const fn level_color(palette: &Palette, level: LogLevel) -> Rgba {
    match level {
        LogLevel::Info => palette.text,
        LogLevel::Success => palette.axis_y,
        LogLevel::Warning => palette.warning,
        LogLevel::Error => palette.error,
        LogLevel::Game => palette.text_secondary,
    }
}

/// The busy indicator, status and progress of a running build.
fn build_row(state: &EditorState) -> impl Element<AppMessage> + use<> {
    let builder = &state.context.builder;
    let row = h_flex()
        .items_center()
        .gap(6.0)
        .child(spinner(SPINNER_RADIUS));
    if builder.total() > 0 {
        row.child(text(format!(
            "{} {}/{}",
            builder.status(),
            builder.done(),
            builder.total()
        )))
        .child(progress_bar(Some(builder.fraction())).w(PROGRESS_WIDTH))
    } else {
        row.child(text(format!("{}...", builder.status())))
    }
}

/// The toolbar: Clear, Copy, the game or build button and the status.
fn toolbar(state: &EditorState) -> impl Element<AppMessage> + use<> {
    let context = &state.context;
    let running_build = context.builder.running();
    let action_button = if running_build {
        button("Cancel Build").on_click(wrap(Message::CancelBuild))
    } else if context.launcher.running() {
        button(action_label(EditorAction::StopGame))
            .on_click(AppMessage::action(EditorAction::StopGame))
    } else {
        button(action_label(EditorAction::PlayGame))
            .on_click(AppMessage::action(EditorAction::PlayGame))
    };
    let bar = h_flex()
        .items_center()
        .gap(6.0)
        .p(4.0)
        .child(button(action_label(EditorAction::ClearConsole)).on_click(wrap(Message::Clear)))
        .child(button("Copy").on_click(wrap(Message::Copy)))
        .child(action_button);
    if running_build {
        bar.child(build_row(state))
    } else {
        let log = &context.console;
        bar.child(
            text(format!(
                "{} lines, {} errors",
                log.lines().len(),
                log.error_count()
            ))
            .tone(Tone::Secondary),
        )
    }
}

/// Builds the console panel.
pub fn view(state: &EditorState) -> View {
    let palette = state.theme.palette;
    let log = &state.context.console;
    let lines: Vec<LogLine> = log
        .lines()
        .iter()
        .map(|line| LogLine::new(line.text.clone()).colored(level_color(&palette, line.level)))
        .collect();
    let count = lines.len();
    let output = log_view(LOG_FOCUS, log_handle(), count, move |row| {
        lines.get(row).cloned().unwrap_or_else(|| LogLine::new(""))
    });
    Box::new(
        v_flex()
            .full()
            .child(toolbar(state))
            .child(v_flex().grow().border(1.0, palette.border).child(output)),
    )
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use voxel_gui::{Gui, Size, Theme};
    use voxel_window::{Event, EventKind};

    use super::*;
    use crate::app::context::EditorContext;

    /// A state with no project open.
    fn state() -> EditorState {
        EditorState::new(EditorContext::default(), Theme::default())
    }

    /// A log of three lines of three levels.
    fn filled() -> ConsoleLog {
        let mut log = ConsoleLog::default();
        log.info("alpha");
        log.error("bravo");
        log.append_stream(LogLevel::Game, "charlie\n");
        log
    }

    /// Every level has its own colour and game output is the quiet one.
    #[test]
    fn levels_have_colours() {
        let palette = Theme::default().palette;
        assert_eq!(level_color(&palette, LogLevel::Info), palette.text);
        assert_eq!(level_color(&palette, LogLevel::Success), palette.axis_y);
        assert_eq!(level_color(&palette, LogLevel::Warning), palette.warning);
        assert_eq!(level_color(&palette, LogLevel::Error), palette.error);
        assert_eq!(
            level_color(&palette, LogLevel::Game),
            palette.text_secondary
        );
    }

    /// Copy takes the whole log when nothing is selected and the characters
    /// between the ends of a selection otherwise.
    #[test]
    fn copy_follows_the_selection() {
        let log = filled();
        let handle = log_state();
        assert_eq!(copy_text(&log, &handle), "alpha\nbravo\ncharlie\n");
        handle.borrow_mut().select(
            voxel_gui::TextPoint { row: 0, column: 2 },
            voxel_gui::TextPoint { row: 2, column: 3 },
        );
        assert_eq!(copy_text(&log, &handle), "pha\nbravo\ncha");
        handle.borrow_mut().select_all(3, 7);
        assert_eq!(copy_text(&log, &handle), "alpha\nbravo\ncharlie");
        assert_eq!(copy_text(&ConsoleLog::default(), &handle), "");
    }

    /// Clear empties the log and the selection.
    #[test]
    fn clear_empties_log_and_selection() {
        let mut state = state();
        state.context.console = filled();
        log_handle().borrow_mut().select_all(3, 7);
        update(&mut state, Message::Clear);
        assert!(state.context.console.lines().is_empty());
        assert!(log_handle().borrow().selection().is_none());
    }

    /// Cancelling with no build running changes nothing.
    #[test]
    fn cancel_without_build_is_harmless() {
        let mut state = state();
        update(&mut state, Message::CancelBuild);
        assert!(!state.context.builder.running());
    }

    /// The panel paints, and its Clear button sends the clear message.
    #[test]
    fn toolbar_buttons_send_messages() {
        let mut state = state();
        state.context.console = filled();
        let mut gui = Gui::<AppMessage>::new(Theme::default());
        let window = Size::new(600.0, 200.0);
        gui.set_time(Duration::ZERO);
        gui.frame(window, 1.0, |_| view(&state));
        assert!(!gui.draw_output().is_empty());
        let mut messages = Vec::new();
        for (pressed, kind) in [
            (false, EventKind::PointerMoved),
            (true, EventKind::MouseButton),
        ] {
            messages.extend(gui.event(&Event {
                x: 30.0,
                y: 16.0,
                pressed,
                ..Event::of(kind)
            }));
        }
        messages.extend(gui.event(&Event {
            x: 30.0,
            y: 16.0,
            pressed: false,
            ..Event::of(EventKind::MouseButton)
        }));
        assert!(messages.iter().any(|message| matches!(
            message,
            AppMessage::Panel(super::super::Message::Console(Message::Clear))
        )));
    }
}
