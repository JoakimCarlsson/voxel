//! The messages of the session protocol: requests, replies, the one-line JSON
//! form they travel in and the transport loop a hosting editor runs.

use voxel_document::{Value, parse_json, write_json};

use super::socket::Listener;

/// The refusal of a request that is not valid JSON.
pub const UNREADABLE_REQUEST: &str = "the request is not a JSON object this build reads";
/// The refusal of every request while attached sessions are turned off.
pub const NOT_ACCEPTING: &str = "this editor is not accepting attached sessions";

/// The label an applied edit gets when the request names none.
const DEFAULT_LABEL: &str = "Edit";

/// A request to an editor session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// Raise the editor window.
    Focus,
    /// Ask the session's name, project and open documents.
    Hello,
    /// Fetch the text of a document, opening it if necessary.
    Document {
        /// The asset-relative document path; empty when the request names none.
        path: String,
    },
    /// Replace a document's state with text as one undo entry.
    Apply {
        /// The asset-relative document path; empty when the request names none.
        path: String,
        /// The undo entry label; empty when the request names none.
        label: String,
        /// The new document text; empty when the request carries none.
        text: String,
    },
    /// Undo the current document's last entry.
    Undo,
    /// Redo the current document's last undone entry.
    Redo,
    /// Describe the current document's history.
    History,
    /// A request this build does not know, holding its name.
    Other(String),
}

impl Request {
    /// An apply request whose label falls back to `Edit` when empty.
    pub fn apply(path: &str, label: &str, text: &str) -> Self {
        Self::Apply {
            path: path.to_owned(),
            label: if label.is_empty() {
                DEFAULT_LABEL.to_owned()
            } else {
                label.to_owned()
            },
            text: text.to_owned(),
        }
    }

    /// The request as the JSON object that travels on the wire.
    pub fn to_value(&self) -> Value {
        let mut out = Value::object();
        out.set("request", Value::text(self.name()));
        match self {
            Self::Document { path } => out.set("path", Value::text(path.as_str())),
            Self::Apply { path, label, text } => {
                out.set("path", Value::text(path.as_str()));
                out.set("label", Value::text(label.as_str()));
                out.set("text", Value::text(text.as_str()));
            }
            _ => {}
        }
        out
    }

    /// The name the request carries in its `request` field.
    pub fn name(&self) -> &str {
        match self {
            Self::Focus => "focus",
            Self::Hello => "hello",
            Self::Document { .. } => "document",
            Self::Apply { .. } => "apply",
            Self::Undo => "undo",
            Self::Redo => "redo",
            Self::History => "history",
            Self::Other(name) => name,
        }
    }

    /// Reads a request from its JSON object; string fields that are absent
    /// read as empty.
    pub fn from_value(value: &Value) -> Self {
        let field = |key: &str| value.string_or_empty(key).to_owned();
        match value.string_or_empty("request") {
            "focus" => Self::Focus,
            "hello" => Self::Hello,
            "document" => Self::Document {
                path: field("path"),
            },
            "apply" => Self::Apply {
                path: field("path"),
                label: field("label"),
                text: field("text"),
            },
            "undo" => Self::Undo,
            "redo" => Self::Redo,
            "history" => Self::History,
            other => Self::Other(other.to_owned()),
        }
    }

    /// The document path of a document or apply request, or the refusal reply
    /// text when it names none.
    pub fn document_path(&self) -> Result<&str, &'static str> {
        match self {
            Self::Document { path } | Self::Apply { path, .. } if !path.is_empty() => Ok(path),
            _ => Err("the request names no document"),
        }
    }
}

/// An editor's answer to a request.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reply {
    /// Whether the editor carried the request out.
    pub ok: bool,
    /// The result payload of an accepted request.
    pub value: Value,
    /// Why the request failed, empty when it succeeded.
    pub error: String,
}

impl Reply {
    /// A failed reply with a reason.
    pub fn failure(error: impl Into<String>) -> Self {
        Self {
            ok: false,
            value: Value::Null,
            error: error.into(),
        }
    }
}

/// Builds the failure reply object a host sends.
pub fn refuse(message: impl Into<String>) -> Value {
    let mut out = Value::object();
    out.set("ok", Value::Bool(false));
    out.set("error", Value::text(message));
    out
}

/// Builds the success reply object a host sends.
pub fn accept(result: Value) -> Value {
    let mut out = Value::object();
    out.set("ok", Value::Bool(true));
    out.set("result", result);
    out
}

/// Reads a reply line.
///
/// A refusal without a message reads as `the editor refused the command`, and
/// a success without a `result` member carries the whole object.
pub fn parse_reply(line: &str) -> Reply {
    let Ok(parsed) = parse_json(line) else {
        return Reply::failure("the editor sent a reply this build cannot read");
    };
    if parsed.find("ok").and_then(Value::as_bool) != Some(true) {
        let message = parsed
            .find("error")
            .and_then(Value::as_str)
            .unwrap_or("the editor refused the command");
        return Reply::failure(message);
    }
    let value = parsed.find("result").cloned().unwrap_or(parsed);
    Reply {
        ok: true,
        value,
        error: String::new(),
    }
}

/// Serialises a value as one line of JSON, without insignificant whitespace.
pub fn to_line(value: &Value) -> String {
    let mut out = String::new();
    let mut in_string = false;
    let mut escaped = false;
    for character in write_json(value).chars() {
        if in_string {
            out.push(character);
            match character {
                _ if escaped => escaped = false,
                '\\' => escaped = true,
                '"' => in_string = false,
                _ => {}
            }
        } else if character == '"' {
            in_string = true;
            out.push(character);
        } else if !character.is_whitespace() {
            out.push(character);
        }
    }
    out
}

/// What a hosting editor does with the requests of attached sessions.
pub trait SessionHost {
    /// Answers one request with a reply object built by [`accept`] or
    /// [`refuse`].
    fn handle(&mut self, request: &Request) -> Value;
}

/// Serves every connection pending on a listener: reads one line, answers it
/// through the host and closes; returns how many connections were answered.
///
/// A connection that sends no line is dropped without a reply, and a line that
/// is not JSON is refused with [`UNREADABLE_REQUEST`].
pub fn serve_pending(listener: &Listener, host: &mut dyn SessionHost) -> usize {
    let mut served = 0;
    while let Some(mut client) = listener.accept() {
        let Ok(line) = client.read_line() else {
            continue;
        };
        let reply = match parse_json(&line) {
            Ok(value) => host.handle(&Request::from_value(&value)),
            Err(_) => refuse(UNREADABLE_REQUEST),
        };
        let _ = client.send_line(&to_line(&reply));
        served += 1;
    }
    served
}
