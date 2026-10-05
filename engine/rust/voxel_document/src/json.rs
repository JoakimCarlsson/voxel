//! A JSON value that keeps object members in insertion order, with the parser
//! and indented writer the document formats use.

use std::fmt::Write as _;

/// Deepest nesting the parser accepts.
const MAX_DEPTH: usize = 128;
/// Spaces per nesting level in written JSON.
const INDENT_WIDTH: usize = 2;
/// Numbers at or above this magnitude are written in exponent form.
const INTEGER_LIMIT: f64 = 1e15;

/// A JSON value: null, boolean, number, string, array or object.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Value {
    /// The null value.
    #[default]
    Null,
    /// A boolean.
    Bool(bool),
    /// A number.
    Number(f64),
    /// A string.
    String(String),
    /// An ordered list.
    Array(Vec<Value>),
    /// Members in insertion order.
    Object(Vec<(String, Value)>),
}

impl Value {
    /// Creates an empty object.
    pub const fn object() -> Self {
        Self::Object(Vec::new())
    }

    /// Creates an empty array.
    pub const fn array() -> Self {
        Self::Array(Vec::new())
    }

    /// Creates a string value.
    pub fn text(value: impl Into<String>) -> Self {
        Self::String(value.into())
    }

    /// Appends an element and turns this value into an array.
    pub fn push(&mut self, value: Self) {
        if let Self::Array(items) = self {
            items.push(value);
        } else {
            *self = Self::Array(vec![value]);
        }
    }

    /// Sets an object member, replacing an existing one in place, and turns this
    /// value into an object.
    pub fn set(&mut self, key: impl Into<String>, value: Self) {
        let key = key.into();
        if !matches!(self, Self::Object(_)) {
            *self = Self::object();
        }
        if let Self::Object(members) = self {
            match members.iter_mut().find(|(name, _)| *name == key) {
                Some((_, slot)) => *slot = value,
                None => members.push((key, value)),
            }
        }
    }

    /// Looks up an object member.
    pub fn find(&self, key: &str) -> Option<&Self> {
        match self {
            Self::Object(members) => members
                .iter()
                .find(|(name, _)| name == key)
                .map(|(_, value)| value),
            _ => None,
        }
    }

    /// The elements of an array; empty for any other kind.
    pub fn items(&self) -> &[Self] {
        match self {
            Self::Array(items) => items,
            _ => &[],
        }
    }

    /// Whether this value is an array.
    pub const fn is_array(&self) -> bool {
        matches!(self, Self::Array(_))
    }

    /// The boolean, when this is one.
    pub const fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(value) => Some(*value),
            _ => None,
        }
    }

    /// The number, when this is one.
    pub const fn as_number(&self) -> Option<f64> {
        match self {
            Self::Number(value) => Some(*value),
            _ => None,
        }
    }

    /// The string, when this is one.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(value) => Some(value),
            _ => None,
        }
    }

    /// Reads a boolean member, or the fallback when absent or not a boolean.
    pub fn bool_or(&self, key: &str, fallback: bool) -> bool {
        self.find(key).and_then(Self::as_bool).unwrap_or(fallback)
    }

    /// Reads a number member, or the fallback when absent or not a number.
    pub fn number_or(&self, key: &str, fallback: f64) -> f64 {
        self.find(key).and_then(Self::as_number).unwrap_or(fallback)
    }

    /// Reads a string member, or an empty string when absent or not a string.
    pub fn string_or_empty(&self, key: &str) -> &str {
        self.find(key).and_then(Self::as_str).unwrap_or("")
    }

    /// Reads a string member, or the fallback when absent or not a string.
    pub fn string_or<'a>(&'a self, key: &str, fallback: &'a str) -> &'a str {
        self.find(key).and_then(Self::as_str).unwrap_or(fallback)
    }
}

/// Parses JSON text.
///
/// Fails with the byte offset on malformed input, trailing content or nesting
/// deeper than 128.
pub fn parse(source: &str) -> Result<Value, String> {
    let mut parser = Parser {
        source: source.as_bytes(),
        offset: 0,
    };
    parser.skip_space();
    let value = parser.parse_value(0)?;
    parser.skip_space();
    if parser.offset != parser.source.len() {
        return Err(parser.fail("trailing content"));
    }
    Ok(value)
}

/// Serialises a value as indented JSON ending in a newline.
pub fn write(value: &Value) -> String {
    let mut out = String::new();
    write_value(&mut out, value, 0);
    out.push('\n');
    out
}

/// A recursive descent parser over the bytes of a UTF-8 document.
struct Parser<'a> {
    /// The document.
    source: &'a [u8],
    /// The next byte to read.
    offset: usize,
}

impl Parser<'_> {
    /// The message of a parse error at the current offset.
    fn fail(&self, reason: &str) -> String {
        format!("json at byte {}: {reason}", self.offset)
    }

    /// Advances past JSON whitespace.
    fn skip_space(&mut self) {
        while matches!(
            self.source.get(self.offset),
            Some(b' ' | b'\t' | b'\n' | b'\r')
        ) {
            self.offset += 1;
        }
    }

    /// The current byte, without consuming it.
    fn peek(&self) -> Result<u8, String> {
        self.source
            .get(self.offset)
            .copied()
            .ok_or_else(|| self.fail("unexpected end of input"))
    }

    /// Consumes the given byte.
    fn expect(&mut self, byte: u8) -> Result<(), String> {
        if self.peek()? != byte {
            return Err(self.fail(&format!("expected {}", char::from(byte))));
        }
        self.offset += 1;
        Ok(())
    }

    /// Consumes a keyword when the input continues with it.
    fn literal(&mut self, word: &str) -> bool {
        if self.source[self.offset..].starts_with(word.as_bytes()) {
            self.offset += word.len();
            true
        } else {
            false
        }
    }

    /// Parses any value at the current position.
    fn parse_value(&mut self, depth: usize) -> Result<Value, String> {
        if depth > MAX_DEPTH {
            return Err(self.fail("nested too deeply"));
        }
        match self.peek()? {
            b'{' => self.parse_object(depth),
            b'[' => self.parse_array(depth),
            b'"' => Ok(Value::String(self.parse_string()?)),
            b't' if self.literal("true") => Ok(Value::Bool(true)),
            b'f' if self.literal("false") => Ok(Value::Bool(false)),
            b'n' if self.literal("null") => Ok(Value::Null),
            b't' | b'f' | b'n' => Err(self.fail("invalid literal")),
            _ => Ok(Value::Number(self.parse_number()?)),
        }
    }

    /// Parses an object.
    fn parse_object(&mut self, depth: usize) -> Result<Value, String> {
        self.expect(b'{')?;
        let mut result = Value::object();
        self.skip_space();
        if self.peek()? == b'}' {
            self.offset += 1;
            return Ok(result);
        }
        loop {
            self.skip_space();
            let key = self.parse_string()?;
            self.skip_space();
            self.expect(b':')?;
            self.skip_space();
            let value = self.parse_value(depth + 1)?;
            result.set(key, value);
            self.skip_space();
            if self.peek()? == b',' {
                self.offset += 1;
                continue;
            }
            self.expect(b'}')?;
            return Ok(result);
        }
    }

    /// Parses an array.
    fn parse_array(&mut self, depth: usize) -> Result<Value, String> {
        self.expect(b'[')?;
        let mut items = Vec::new();
        self.skip_space();
        if self.peek()? == b']' {
            self.offset += 1;
            return Ok(Value::Array(items));
        }
        loop {
            self.skip_space();
            items.push(self.parse_value(depth + 1)?);
            self.skip_space();
            if self.peek()? == b',' {
                self.offset += 1;
                continue;
            }
            self.expect(b']')?;
            return Ok(Value::Array(items));
        }
    }

    /// Parses a quoted string and decodes its escapes.
    fn parse_string(&mut self) -> Result<String, String> {
        self.expect(b'"')?;
        let mut bytes = Vec::new();
        loop {
            let Some(&byte) = self.source.get(self.offset) else {
                return Err(self.fail("unterminated string"));
            };
            self.offset += 1;
            match byte {
                b'"' => break,
                b'\\' => self.parse_escape(&mut bytes)?,
                _ => bytes.push(byte),
            }
        }
        String::from_utf8(bytes).map_err(|_| self.fail("string is not valid UTF-8"))
    }

    /// Decodes one escape sequence, after its backslash, into `bytes`.
    fn parse_escape(&mut self, bytes: &mut Vec<u8>) -> Result<(), String> {
        let Some(&escape) = self.source.get(self.offset) else {
            return Err(self.fail("unterminated escape"));
        };
        self.offset += 1;
        let plain = match escape {
            b'"' | b'\\' | b'/' => escape,
            b'b' => 0x08,
            b'f' => 0x0C,
            b'n' => b'\n',
            b'r' => b'\r',
            b't' => b'\t',
            b'u' => {
                let unit = self.parse_escape_unit()?;
                let mut buffer = [0; 4];
                bytes.extend_from_slice(unit.encode_utf8(&mut buffer).as_bytes());
                return Ok(());
            }
            _ => return Err(self.fail("unknown escape")),
        };
        bytes.push(plain);
        Ok(())
    }

    /// Decodes the four hexadecimal digits of a `\u` escape, combining a
    /// surrogate pair and replacing a lone surrogate with U+FFFD.
    fn parse_escape_unit(&mut self) -> Result<char, String> {
        let first = self.parse_hex4()?;
        if !(0xD800..0xDC00).contains(&first) {
            return Ok(char::from_u32(first).unwrap_or(char::REPLACEMENT_CHARACTER));
        }
        let paired = self.source[self.offset..].starts_with(b"\\u");
        if paired {
            let saved = self.offset;
            self.offset += 2;
            let second = self.parse_hex4()?;
            if (0xDC00..0xE000).contains(&second) {
                let code = 0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00);
                return Ok(char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER));
            }
            self.offset = saved;
        }
        Ok(char::REPLACEMENT_CHARACTER)
    }

    /// Reads four hexadecimal digits.
    fn parse_hex4(&mut self) -> Result<u32, String> {
        if self.offset + 4 > self.source.len() {
            return Err(self.fail("short unicode escape"));
        }
        let mut code = 0_u32;
        for _ in 0..4 {
            let digit = self.source[self.offset];
            self.offset += 1;
            let value = char::from(digit)
                .to_digit(16)
                .ok_or_else(|| self.fail("invalid unicode escape"))?;
            code = (code << 4) | value;
        }
        Ok(code)
    }

    /// Parses a number token the way `std::stod` reads its longest valid prefix.
    fn parse_number(&mut self) -> Result<f64, String> {
        let start = self.offset;
        if self.source.get(self.offset) == Some(&b'-') {
            self.offset += 1;
        }
        while matches!(
            self.source.get(self.offset),
            Some(b'0'..=b'9' | b'.' | b'e' | b'E' | b'+' | b'-')
        ) {
            self.offset += 1;
        }
        if self.offset == start {
            return Err(self.fail("expected a value"));
        }
        let token = String::from_utf8_lossy(&self.source[start..self.offset]).into_owned();
        number_prefix(&token)
            .and_then(|prefix| prefix.parse::<f64>().ok().map(|number| (number, prefix)))
            .filter(|(number, prefix)| number.is_finite() && !underflows(*number, prefix))
            .map(|(number, _)| number)
            .ok_or_else(|| self.fail(&format!("invalid number {token}")))
    }
}

/// Whether a parsed number lost its magnitude to underflow, which `std::stod`
/// reports as a range error: a subnormal, or zero from digits that are not zero.
fn underflows(number: f64, token: &str) -> bool {
    if number != 0.0 {
        return number.abs() < f64::MIN_POSITIVE;
    }
    let mantissa = token.split(['e', 'E']).next().unwrap_or("");
    mantissa.bytes().any(|byte| matches!(byte, b'1'..=b'9'))
}

/// The longest prefix of `token` that is a decimal number.
fn number_prefix(token: &str) -> Option<&str> {
    let bytes = token.as_bytes();
    let mut end = 0;
    if matches!(bytes.first(), Some(b'+' | b'-')) {
        end += 1;
    }
    let digits_start = end;
    while bytes.get(end).is_some_and(u8::is_ascii_digit) {
        end += 1;
    }
    let mut digits = end - digits_start;
    if bytes.get(end) == Some(&b'.') {
        end += 1;
        let fraction_start = end;
        while bytes.get(end).is_some_and(u8::is_ascii_digit) {
            end += 1;
        }
        digits += end - fraction_start;
    }
    if digits == 0 {
        return None;
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let mut exponent = end + 1;
        if matches!(bytes.get(exponent), Some(b'+' | b'-')) {
            exponent += 1;
        }
        let exponent_digits = exponent;
        while bytes.get(exponent).is_some_and(u8::is_ascii_digit) {
            exponent += 1;
        }
        if exponent > exponent_digits {
            end = exponent;
        }
    }
    token.get(..end)
}

/// Appends a quoted, escaped string.
fn write_string(out: &mut String, text: &str) {
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            control if u32::from(control) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(control));
            }
            other => out.push(other),
        }
    }
    out.push('"');
}

/// Appends a number as an integer when it is whole and below 1e15, otherwise
/// with nine significant digits as `printf("%.9g")` prints them.
fn write_number(out: &mut String, value: f64) {
    if value == value.floor() && value.abs() < INTEGER_LIMIT {
        let _ = write!(out, "{}", value as i64);
    } else {
        out.push_str(&format_general(value, 9));
    }
}

/// Formats a number like `printf("%.{precision}g")`.
fn format_general(value: f64, precision: usize) -> String {
    if value.is_nan() {
        return if value.is_sign_negative() {
            "-nan"
        } else {
            "nan"
        }
        .to_owned();
    }
    if value.is_infinite() {
        return if value < 0.0 { "-inf" } else { "inf" }.to_owned();
    }
    let scientific = format!("{:.*e}", precision - 1, value);
    let Some((mantissa, exponent)) = scientific.split_once('e') else {
        return scientific;
    };
    let exponent: i32 = exponent.parse().unwrap_or(0);
    if exponent < -4 || exponent >= precision as i32 {
        let mantissa = strip_zeros(mantissa);
        let sign = if exponent < 0 { '-' } else { '+' };
        return format!("{mantissa}e{sign}{:02}", exponent.abs());
    }
    let decimals = (precision as i32 - 1 - exponent).max(0) as usize;
    strip_zeros(&format!("{value:.decimals$}")).to_owned()
}

/// Removes trailing zeros after a decimal point, and the point itself when no
/// digit follows it.
fn strip_zeros(text: &str) -> &str {
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        text
    }
}

/// Appends indentation for a nesting level.
fn write_indent(out: &mut String, depth: usize) {
    out.extend(std::iter::repeat_n(' ', depth * INDENT_WIDTH));
}

/// Appends a value as indented JSON.
fn write_value(out: &mut String, value: &Value, depth: usize) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(flag) => out.push_str(if *flag { "true" } else { "false" }),
        Value::Number(number) => write_number(out, *number),
        Value::String(text) => write_string(out, text),
        Value::Array(items) if items.is_empty() => out.push_str("[]"),
        Value::Array(items) => {
            out.push_str("[\n");
            for (index, item) in items.iter().enumerate() {
                write_indent(out, depth + 1);
                write_value(out, item, depth + 1);
                out.push_str(if index + 1 < items.len() { ",\n" } else { "\n" });
            }
            write_indent(out, depth);
            out.push(']');
        }
        Value::Object(members) if members.is_empty() => out.push_str("{}"),
        Value::Object(members) => {
            out.push_str("{\n");
            for (index, (key, member)) in members.iter().enumerate() {
                write_indent(out, depth + 1);
                write_string(out, key);
                out.push_str(": ");
                write_value(out, member, depth + 1);
                out.push_str(if index + 1 < members.len() {
                    ",\n"
                } else {
                    "\n"
                });
            }
            write_indent(out, depth);
            out.push('}');
        }
    }
}
