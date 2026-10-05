//! The text editing model behind a field: a string with a caret, a selection,
//! word movement, undo and clipboard operations, for one line or many.
//!
//! All positions are byte offsets that sit on character boundaries. The model
//! has no layout: moving up and down in a multi-line text goes by character
//! column within logical lines, and mapping the pointer to a position is the
//! widget's job.

use std::ops::Range;

use crate::input::{Clipboard, KeyEvent, ModifiersExt, PhysicalKey};

/// How many states the undo stack keeps.
const HISTORY_LIMIT: usize = 256;

/// What the model did with a key.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EditOutcome {
    /// Not an editing key; the caller may give it to someone else.
    Ignored,
    /// Used, and the text is as it was; the caret or the selection may have moved.
    Handled,
    /// Used, and the text changed.
    Changed,
}

/// A saved state for undo.
#[derive(Clone, Debug, PartialEq)]
struct Snapshot {
    /// The text.
    text: String,
    /// The caret.
    caret: usize,
    /// The other end of the selection.
    anchor: usize,
}

/// What kind of edit the last one was, for merging typing into one undo step.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum EditKind {
    /// Characters typed.
    Typing,
    /// Backspace pressed.
    Backspace,
    /// Delete pressed.
    Delete,
}

/// How a character groups with its neighbours for word movement.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum CharClass {
    /// Letters, digits and underscores.
    Word,
    /// Spaces and newlines.
    Space,
    /// Anything else.
    Punctuation,
}

/// The class of a character.
fn class_of(character: char) -> CharClass {
    if character.is_alphanumeric() || character == '_' {
        CharClass::Word
    } else if character.is_whitespace() {
        CharClass::Space
    } else {
        CharClass::Punctuation
    }
}

/// A string being edited.
#[derive(Clone, Debug)]
pub struct TextEdit {
    /// The text.
    text: String,
    /// The end of the selection that moves.
    caret: usize,
    /// The end of the selection that stays.
    anchor: usize,
    /// Whether newlines are allowed.
    multiline: bool,
    /// States to go back to.
    undo: Vec<Snapshot>,
    /// States to go forward to.
    redo: Vec<Snapshot>,
    /// The kind of the last edit, while it can still absorb the next.
    last: Option<EditKind>,
    /// The column up and down keep to across short lines.
    column: Option<usize>,
}

impl TextEdit {
    /// An editor over text, with the caret at the end.
    pub fn new(text: impl Into<String>, multiline: bool) -> Self {
        let mut text: String = text.into();
        if !multiline {
            text = flatten(&text);
        }
        let end = text.len();
        Self {
            text,
            caret: end,
            anchor: end,
            multiline,
            undo: Vec::new(),
            redo: Vec::new(),
            last: None,
            column: None,
        }
    }

    /// An editor of one line.
    pub fn single_line(text: impl Into<String>) -> Self {
        Self::new(text, false)
    }

    /// An editor of many lines.
    pub fn multi_line(text: impl Into<String>) -> Self {
        Self::new(text, true)
    }

    /// The text.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Whether newlines are allowed.
    pub fn is_multiline(&self) -> bool {
        self.multiline
    }

    /// The caret as a byte offset.
    pub fn caret(&self) -> usize {
        self.caret
    }

    /// The fixed end of the selection as a byte offset.
    pub fn anchor(&self) -> usize {
        self.anchor
    }

    /// The selected bytes, if any.
    pub fn selection(&self) -> Option<Range<usize>> {
        (self.caret != self.anchor)
            .then(|| self.caret.min(self.anchor)..self.caret.max(self.anchor))
    }

    /// The selected text, if any.
    pub fn selected_text(&self) -> Option<&str> {
        self.selection().map(|range| &self.text[range])
    }

    /// Replaces the text from outside, keeping the history only when nothing
    /// changed. The caret goes to the end.
    pub fn set_text(&mut self, text: &str) {
        let text = if self.multiline {
            text.to_owned()
        } else {
            flatten(text)
        };
        if text == self.text {
            return;
        }
        self.text = text;
        self.caret = self.text.len();
        self.anchor = self.caret;
        self.undo.clear();
        self.redo.clear();
        self.last = None;
        self.column = None;
    }

    /// Moves the caret to a byte offset, extending the selection when asked.
    pub fn set_caret(&mut self, byte: usize, extend: bool) {
        self.caret = self.snap(byte);
        if !extend {
            self.anchor = self.caret;
        }
        self.last = None;
        self.column = None;
    }

    /// Selects a range of bytes, the caret at its end.
    pub fn select(&mut self, range: Range<usize>) {
        self.anchor = self.snap(range.start);
        self.caret = self.snap(range.end);
        self.last = None;
        self.column = None;
    }

    /// Selects everything.
    pub fn select_all(&mut self) {
        self.select(0..self.text.len());
    }

    /// Selects the word around a byte offset.
    pub fn select_word_at(&mut self, byte: usize) {
        let byte = self.snap(byte);
        let class = self.text[byte..]
            .chars()
            .next()
            .or_else(|| self.text[..byte].chars().next_back())
            .map(class_of);
        let Some(class) = class else {
            return;
        };
        let mut start = byte;
        while let Some(character) = self.text[..start].chars().next_back() {
            if class_of(character) != class {
                break;
            }
            start -= character.len_utf8();
        }
        let mut end = byte;
        while let Some(character) = self.text[end..].chars().next() {
            if class_of(character) != class {
                break;
            }
            end += character.len_utf8();
        }
        self.select(start..end);
    }

    /// Selects the logical line around a byte offset.
    pub fn select_line_at(&mut self, byte: usize) {
        let byte = self.snap(byte);
        self.select(self.line_start(byte)..self.line_end(byte));
    }

    /// The offset of the start of the line a byte is on.
    pub fn line_start(&self, byte: usize) -> usize {
        self.text[..byte].rfind('\n').map_or(0, |at| at + 1)
    }

    /// The offset of the end of the line a byte is on.
    pub fn line_end(&self, byte: usize) -> usize {
        self.text[byte..]
            .find('\n')
            .map_or(self.text.len(), |at| byte + at)
    }

    /// The byte ranges of the logical lines, without their newlines.
    pub fn lines(&self) -> Vec<Range<usize>> {
        let mut lines = Vec::new();
        let mut start = 0;
        for piece in self.text.split('\n') {
            lines.push(start..start + piece.len());
            start += piece.len() + 1;
        }
        lines
    }

    /// The nearest character boundary at or before a byte offset.
    fn snap(&self, byte: usize) -> usize {
        let mut byte = byte.min(self.text.len());
        while !self.text.is_char_boundary(byte) {
            byte -= 1;
        }
        byte
    }

    /// The boundary of the character before a byte offset.
    fn previous(&self, byte: usize) -> usize {
        self.text[..byte]
            .chars()
            .next_back()
            .map_or(0, |character| byte - character.len_utf8())
    }

    /// The boundary of the character after a byte offset.
    fn next(&self, byte: usize) -> usize {
        self.text[byte..]
            .chars()
            .next()
            .map_or(self.text.len(), |character| byte + character.len_utf8())
    }

    /// The start of the word before a byte offset.
    fn word_before(&self, byte: usize) -> usize {
        let mut at = byte;
        while let Some(character) = self.text[..at].chars().next_back() {
            if class_of(character) != CharClass::Space {
                break;
            }
            at -= character.len_utf8();
        }
        let class = self.text[..at].chars().next_back().map(class_of);
        while let Some(character) = self.text[..at].chars().next_back() {
            if Some(class_of(character)) != class {
                break;
            }
            at -= character.len_utf8();
        }
        at
    }

    /// The end of the word after a byte offset.
    fn word_after(&self, byte: usize) -> usize {
        let mut at = byte;
        let class = self.text[at..].chars().next().map(class_of);
        while let Some(character) = self.text[at..].chars().next() {
            if Some(class_of(character)) != class {
                break;
            }
            at += character.len_utf8();
        }
        while let Some(character) = self.text[at..].chars().next() {
            if class_of(character) != CharClass::Space {
                break;
            }
            at += character.len_utf8();
        }
        at
    }

    /// Records the state for undo before an edit of a kind, unless the edit
    /// merges into the last one.
    fn checkpoint(&mut self, kind: Option<EditKind>) {
        let merges = kind.is_some() && self.last == kind;
        if !merges {
            self.undo.push(Snapshot {
                text: self.text.clone(),
                caret: self.caret,
                anchor: self.anchor,
            });
            if self.undo.len() > HISTORY_LIMIT {
                self.undo.remove(0);
            }
        }
        self.redo.clear();
        self.last = kind;
        self.column = None;
    }

    /// Removes the selection; true when there was one.
    fn remove_selection(&mut self) -> bool {
        let Some(range) = self.selection() else {
            return false;
        };
        self.caret = range.start;
        self.anchor = range.start;
        self.text.replace_range(range, "");
        true
    }

    /// Types text over the selection.
    pub fn insert(&mut self, text: &str) -> EditOutcome {
        let text = if self.multiline {
            text.to_owned()
        } else {
            flatten(text)
        };
        if text.is_empty() && self.selection().is_none() {
            return EditOutcome::Handled;
        }
        let breaks_word = text.chars().any(char::is_whitespace);
        let kind = if self.selection().is_some() || breaks_word {
            None
        } else {
            Some(EditKind::Typing)
        };
        self.checkpoint(kind);
        self.remove_selection();
        self.text.insert_str(self.caret, &text);
        self.caret += text.len();
        self.anchor = self.caret;
        if breaks_word {
            self.last = None;
        }
        EditOutcome::Changed
    }

    /// Deletes the selection, or the character (or word) before the caret.
    pub fn delete_backward(&mut self, word: bool) -> EditOutcome {
        if self.selection().is_none() && self.caret == 0 {
            return EditOutcome::Handled;
        }
        let kind = if self.selection().is_some() || word {
            None
        } else {
            Some(EditKind::Backspace)
        };
        self.checkpoint(kind);
        if !self.remove_selection() {
            let start = if word {
                self.word_before(self.caret)
            } else {
                self.previous(self.caret)
            };
            self.text.replace_range(start..self.caret, "");
            self.caret = start;
            self.anchor = start;
        }
        EditOutcome::Changed
    }

    /// Deletes the selection, or the character (or word) after the caret.
    pub fn delete_forward(&mut self, word: bool) -> EditOutcome {
        if self.selection().is_none() && self.caret == self.text.len() {
            return EditOutcome::Handled;
        }
        let kind = if self.selection().is_some() || word {
            None
        } else {
            Some(EditKind::Delete)
        };
        self.checkpoint(kind);
        if !self.remove_selection() {
            let end = if word {
                self.word_after(self.caret)
            } else {
                self.next(self.caret)
            };
            self.text.replace_range(self.caret..end, "");
        }
        EditOutcome::Changed
    }

    /// Moves the caret one character or word left, or collapses a selection to
    /// its start.
    pub fn move_left(&mut self, extend: bool, word: bool) {
        let target = match self.selection() {
            Some(range) if !extend && !word => range.start,
            _ if word => self.word_before(self.caret),
            _ => self.previous(self.caret),
        };
        self.set_caret(target, extend);
    }

    /// Moves the caret one character or word right, or collapses a selection to
    /// its end.
    pub fn move_right(&mut self, extend: bool, word: bool) {
        let target = match self.selection() {
            Some(range) if !extend && !word => range.end,
            _ if word => self.word_after(self.caret),
            _ => self.next(self.caret),
        };
        self.set_caret(target, extend);
    }

    /// Moves the caret to the start of its line, or of the text.
    pub fn move_home(&mut self, extend: bool, whole: bool) {
        let target = if whole {
            0
        } else {
            self.line_start(self.caret)
        };
        self.set_caret(target, extend);
    }

    /// Moves the caret to the end of its line, or of the text.
    pub fn move_end(&mut self, extend: bool, whole: bool) {
        let target = if whole {
            self.text.len()
        } else {
            self.line_end(self.caret)
        };
        self.set_caret(target, extend);
    }

    /// Moves the caret up or down a logical line, keeping its column.
    pub fn move_vertical(&mut self, down: bool, extend: bool) {
        let start = self.line_start(self.caret);
        let column = self
            .column
            .unwrap_or_else(|| self.text[start..self.caret].chars().count());
        let target_start = if down {
            match self.text[self.caret..].find('\n') {
                Some(at) => self.caret + at + 1,
                None => {
                    self.set_caret(self.text.len(), extend);
                    return;
                }
            }
        } else if start == 0 {
            self.set_caret(0, extend);
            return;
        } else {
            self.line_start(start - 1)
        };
        let target_end = self.line_end(target_start);
        let mut at = target_start;
        for character in self.text[target_start..target_end].chars().take(column) {
            at += character.len_utf8();
        }
        self.set_caret(at, extend);
        self.column = Some(column);
    }

    /// The selected text for the clipboard.
    pub fn copy(&self) -> Option<String> {
        self.selected_text().map(str::to_owned)
    }

    /// Removes the selection and returns it for the clipboard.
    pub fn cut(&mut self) -> Option<String> {
        let text = self.copy()?;
        self.checkpoint(None);
        self.remove_selection();
        Some(text)
    }

    /// Goes back one undo step; true when there was one.
    pub fn undo(&mut self) -> bool {
        let Some(snapshot) = self.undo.pop() else {
            return false;
        };
        self.redo.push(Snapshot {
            text: self.text.clone(),
            caret: self.caret,
            anchor: self.anchor,
        });
        self.restore(snapshot);
        true
    }

    /// Goes forward one step; true when there was one.
    pub fn redo(&mut self) -> bool {
        let Some(snapshot) = self.redo.pop() else {
            return false;
        };
        self.undo.push(Snapshot {
            text: self.text.clone(),
            caret: self.caret,
            anchor: self.anchor,
        });
        self.restore(snapshot);
        true
    }

    /// Puts a saved state back.
    fn restore(&mut self, snapshot: Snapshot) {
        self.text = snapshot.text;
        self.caret = snapshot.caret;
        self.anchor = snapshot.anchor;
        self.last = None;
        self.column = None;
    }

    /// Applies an editing key; the clipboard serves copy, cut and paste.
    pub fn handle_key(&mut self, key: &KeyEvent, clipboard: &Clipboard) -> EditOutcome {
        if !key.pressed {
            return EditOutcome::Ignored;
        }
        let modifiers = key.modifiers;
        let (shift, command, alt) = (modifiers.shift(), modifiers.command(), modifiers.alt());
        if alt {
            return EditOutcome::Ignored;
        }
        match key.key {
            PhysicalKey::Left => self.moved(|edit| edit.move_left(shift, command)),
            PhysicalKey::Right => self.moved(|edit| edit.move_right(shift, command)),
            PhysicalKey::Home => self.moved(|edit| edit.move_home(shift, command)),
            PhysicalKey::End => self.moved(|edit| edit.move_end(shift, command)),
            PhysicalKey::Up if self.multiline => {
                self.moved(|edit| edit.move_vertical(false, shift))
            }
            PhysicalKey::Down if self.multiline => {
                self.moved(|edit| edit.move_vertical(true, shift))
            }
            PhysicalKey::Backspace => self.delete_backward(command),
            PhysicalKey::Delete => self.delete_forward(command),
            PhysicalKey::Enter | PhysicalKey::KeypadEnter if self.multiline && !command => {
                self.insert("\n")
            }
            PhysicalKey::A if command => self.moved(Self::select_all),
            PhysicalKey::C if command => {
                if let Some(text) = self.copy() {
                    clipboard.set_text(&text);
                }
                EditOutcome::Handled
            }
            PhysicalKey::X if command => match self.cut() {
                Some(text) => {
                    clipboard.set_text(&text);
                    EditOutcome::Changed
                }
                None => EditOutcome::Handled,
            },
            PhysicalKey::V if command => match clipboard.text() {
                Some(text) if !text.is_empty() => {
                    self.last = None;
                    self.insert(&text)
                }
                _ => EditOutcome::Handled,
            },
            PhysicalKey::Z if command && shift => self.history(Self::redo),
            PhysicalKey::Z if command => self.history(Self::undo),
            PhysicalKey::Y if command => self.history(Self::redo),
            _ => EditOutcome::Ignored,
        }
    }

    /// Runs a caret movement and reports it as handled.
    fn moved(&mut self, movement: impl FnOnce(&mut Self)) -> EditOutcome {
        movement(self);
        EditOutcome::Handled
    }

    /// Runs an undo or redo and reports whether the text may have changed.
    fn history(&mut self, step: impl FnOnce(&mut Self) -> bool) -> EditOutcome {
        if step(self) {
            EditOutcome::Changed
        } else {
            EditOutcome::Handled
        }
    }
}

/// Text on one line: newlines and tabs become spaces.
fn flatten(text: &str) -> String {
    text.replace("\r\n", " ").replace(['\n', '\r', '\t'], " ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::Modifiers;

    /// A press of a key with modifiers.
    fn press(key: PhysicalKey, modifiers: u32) -> KeyEvent {
        KeyEvent {
            key,
            character: None,
            modifiers: Modifiers(modifiers),
            pressed: true,
            repeat: false,
        }
    }

    /// Typing inserts at the caret and replaces a selection.
    #[test]
    fn typing_and_replacing() {
        let mut edit = TextEdit::single_line("");
        edit.insert("abc");
        assert_eq!(edit.text(), "abc");
        edit.select(1..2);
        edit.insert("XY");
        assert_eq!(edit.text(), "aXYc");
        assert_eq!(edit.caret(), 3);
        assert!(edit.selection().is_none());
    }

    /// Backspace and delete respect multi-byte characters.
    #[test]
    fn deletion_respects_characters() {
        let mut edit = TextEdit::single_line("aé😀b");
        edit.set_caret(7, false);
        edit.delete_backward(false);
        assert_eq!(edit.text(), "aéb");
        edit.set_caret(1, false);
        edit.delete_forward(false);
        assert_eq!(edit.text(), "ab");
        edit.set_caret(0, false);
        assert_eq!(edit.delete_backward(false), EditOutcome::Handled);
        edit.set_caret(2, false);
        assert_eq!(edit.delete_forward(false), EditOutcome::Handled);
    }

    /// Word movement and deletion skip runs of the same class.
    #[test]
    fn word_movement() {
        let mut edit = TextEdit::single_line("foo bar_baz  (qux)");
        edit.set_caret(0, false);
        edit.move_right(false, true);
        assert_eq!(edit.caret(), 4);
        edit.move_right(false, true);
        assert_eq!(edit.caret(), 13);
        edit.move_right(false, true);
        assert_eq!(edit.caret(), 14);
        edit.move_left(false, true);
        assert_eq!(edit.caret(), 13);
        edit.move_left(false, true);
        assert_eq!(edit.caret(), 4);
        edit.set_caret(7, false);
        edit.delete_backward(true);
        assert_eq!(edit.text(), "foo _baz  (qux)");
        edit.set_caret(0, false);
        edit.delete_forward(true);
        assert_eq!(edit.text(), "_baz  (qux)");
    }

    /// Shift extends the selection and a plain arrow collapses it to the edge.
    #[test]
    fn selection_and_collapse() {
        let mut edit = TextEdit::single_line("hello");
        edit.set_caret(1, false);
        edit.move_right(true, false);
        edit.move_right(true, false);
        assert_eq!(edit.selection(), Some(1..3));
        assert_eq!(edit.selected_text(), Some("el"));
        edit.move_left(false, false);
        assert_eq!(edit.caret(), 1);
        assert!(edit.selection().is_none());
        edit.select_all();
        edit.move_right(false, false);
        assert_eq!(edit.caret(), 5);
    }

    /// Double click selects the word under the byte.
    #[test]
    fn select_word_and_line() {
        let mut edit = TextEdit::multi_line("one two\nthree");
        edit.select_word_at(5);
        assert_eq!(edit.selected_text(), Some("two"));
        edit.select_word_at(7);
        assert_eq!(edit.selected_text(), Some("\n"));
        edit.select_line_at(10);
        assert_eq!(edit.selected_text(), Some("three"));
    }

    /// Typing merges into one undo step until a space; undo and redo walk it.
    #[test]
    fn undo_coalesces_typing() {
        let mut edit = TextEdit::single_line("");
        for character in "hello world".chars() {
            edit.insert(&character.to_string());
        }
        assert_eq!(edit.text(), "hello world");
        assert!(edit.undo());
        assert_eq!(edit.text(), "hello ");
        assert!(edit.undo());
        assert_eq!(edit.text(), "hello");
        assert!(edit.undo());
        assert_eq!(edit.text(), "");
        assert!(!edit.undo());
        assert!(edit.redo());
        assert_eq!(edit.text(), "hello");
        edit.insert("!");
        assert!(!edit.redo());
    }

    /// Moving the caret ends a typing run.
    #[test]
    fn moving_breaks_the_typing_run() {
        let mut edit = TextEdit::single_line("");
        edit.insert("a");
        edit.insert("b");
        edit.move_left(false, false);
        edit.insert("c");
        assert_eq!(edit.text(), "acb");
        edit.undo();
        assert_eq!(edit.text(), "ab");
        edit.undo();
        assert_eq!(edit.text(), "");
    }

    /// Single-line text flattens pasted newlines and multi-line keeps them.
    #[test]
    fn newlines_follow_mode() {
        let mut single = TextEdit::single_line("");
        single.insert("a\nb\r\nc");
        assert_eq!(single.text(), "a b c");
        let mut multi = TextEdit::multi_line("");
        multi.insert("a\nb");
        assert_eq!(multi.text(), "a\nb");
        assert_eq!(multi.lines(), vec![0..1, 2..3]);
    }

    /// Up and down keep the column across a short line.
    #[test]
    fn vertical_movement_keeps_column() {
        let mut edit = TextEdit::multi_line("abcdef\nab\nabcdef");
        edit.set_caret(5, false);
        edit.move_vertical(true, false);
        assert_eq!(edit.caret(), 9);
        edit.move_vertical(true, false);
        assert_eq!(edit.caret(), 15);
        edit.move_vertical(false, false);
        edit.move_vertical(false, false);
        assert_eq!(edit.caret(), 5);
        edit.move_vertical(false, false);
        assert_eq!(edit.caret(), 0);
        edit.set_caret(14, false);
        edit.move_vertical(true, false);
        assert_eq!(edit.caret(), 16);
    }

    /// The key map drives copy, cut, paste, select all and undo with the clipboard.
    #[test]
    fn key_map_with_clipboard() {
        let clipboard = Clipboard::memory();
        let mut edit = TextEdit::single_line("hello");
        let control = Modifiers::CONTROL;
        assert_eq!(
            edit.handle_key(&press(PhysicalKey::A, control), &clipboard),
            EditOutcome::Handled
        );
        assert_eq!(
            edit.handle_key(&press(PhysicalKey::C, control), &clipboard),
            EditOutcome::Handled
        );
        assert_eq!(clipboard.text().as_deref(), Some("hello"));
        assert_eq!(
            edit.handle_key(&press(PhysicalKey::X, control), &clipboard),
            EditOutcome::Changed
        );
        assert_eq!(edit.text(), "");
        assert_eq!(
            edit.handle_key(&press(PhysicalKey::V, control), &clipboard),
            EditOutcome::Changed
        );
        assert_eq!(edit.text(), "hello");
        assert_eq!(
            edit.handle_key(&press(PhysicalKey::Z, control), &clipboard),
            EditOutcome::Changed
        );
        assert_eq!(edit.text(), "");
        assert_eq!(
            edit.handle_key(
                &press(PhysicalKey::Z, control | Modifiers::SHIFT),
                &clipboard
            ),
            EditOutcome::Changed
        );
        assert_eq!(edit.text(), "hello");
        assert_eq!(
            edit.handle_key(&press(PhysicalKey::Backspace, 0), &clipboard),
            EditOutcome::Changed
        );
        assert_eq!(edit.text(), "hell");
        assert_eq!(
            edit.handle_key(&press(PhysicalKey::Tab, 0), &clipboard),
            EditOutcome::Ignored
        );
        assert_eq!(
            edit.handle_key(&press(PhysicalKey::Enter, 0), &clipboard),
            EditOutcome::Ignored
        );
    }

    /// Enter inserts a newline only in a multi-line editor.
    #[test]
    fn enter_in_multiline() {
        let clipboard = Clipboard::memory();
        let mut edit = TextEdit::multi_line("ab");
        edit.set_caret(1, false);
        assert_eq!(
            edit.handle_key(&press(PhysicalKey::Enter, 0), &clipboard),
            EditOutcome::Changed
        );
        assert_eq!(edit.text(), "a\nb");
    }

    /// External text replacement resets the history and the selection.
    #[test]
    fn set_text_resets() {
        let mut edit = TextEdit::single_line("a");
        edit.insert("b");
        edit.set_text("zzz");
        assert_eq!(edit.text(), "zzz");
        assert_eq!(edit.caret(), 3);
        assert!(!edit.undo());
        edit.set_caret(1, false);
        edit.set_text("zzz");
        assert_eq!(edit.caret(), 1);
    }
}
