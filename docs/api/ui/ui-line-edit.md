# LineEdit

```cpp
#include <voxel/ui_line_edit.hpp>
```

A single-line text field. It takes keyboard focus, clips its contents, and
scrolls horizontally to keep the caret visible.

```cpp
auto& name = form.add<voxel::ui::LineEdit>();
name.set_placeholder("Player name");
name.set_max_length(24);
name.on_text_submitted = [this](const std::string& value) { join(value); };
```

`set_caret`, `select_all`, `deselect` and `has_selection` drive the caret and
selection from code.

Typed characters arrive as `EventKind::Text` events carrying UTF-8, so input
methods and non-Latin keyboards work. Caret movement steps over whole UTF-8
sequences rather than bytes, which is why `caret()` is a byte index into
`text()` and never lands inside a character.

| Input | Effect |
| --- | --- |
| left, right | move the caret, or collapse the selection |
| shift with left, right | extend the selection |
| home, end | jump to either end |
| backspace, delete | erase the selection, or one character |
| ctrl+A | select everything |
| enter | fire `on_text_submitted` |
| escape | release focus |
| click, drag | place the caret, select a range |

`on_text_changed` fires on every edit; `on_text_submitted` only on enter.
`set_text` replaces the content without firing either, which is what a game
uses to seed a field.

`set_editable(false)` draws the `read_only` stylebox and refuses edits while
still allowing selection. `set_secret(true)` renders one asterisk per character
and is what a password field wants. `set_max_length` caps the byte length,
ignored when zero.

The engine starts and stops platform text input from `Ui::wants_keyboard`, so a
focused field gets an on-screen or composed keyboard without the game asking.
