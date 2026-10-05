//! Reading numbers the way the C++ standard library's `stoull` and `stod` do:
//! blanks first, the longest numeric prefix, and a failure that names the
//! function.

/// Splits a leading sign off the text after its leading blanks.
fn signed(text: &str) -> (bool, &str) {
    let trimmed = text.trim_start_matches([' ', '\t', '\n', '\r', '\x0b', '\x0c']);
    match trimmed.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, trimmed.strip_prefix('+').unwrap_or(trimmed)),
    }
}

/// Reads the digits at the start of the text as an unsigned integer; a leading
/// minus negates it modulo 2^64. The error is the function's name.
pub fn stoull(text: &str) -> Result<u64, String> {
    let (negative, rest) = signed(text);
    let digits: &str = &rest[..rest
        .find(|character: char| !character.is_ascii_digit())
        .unwrap_or(rest.len())];
    if digits.is_empty() {
        return Err("stoull".to_owned());
    }
    let value: u64 = digits.parse().map_err(|_| "stoull".to_owned())?;
    Ok(if negative {
        value.wrapping_neg()
    } else {
        value
    })
}

/// The length of the longest decimal floating-point literal at the start of the
/// text, zero when there is none.
fn literal_length(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut index = 0;
    let mut digits = 0;
    while bytes.get(index).is_some_and(u8::is_ascii_digit) {
        index += 1;
        digits += 1;
    }
    if bytes.get(index) == Some(&b'.') {
        index += 1;
        while bytes.get(index).is_some_and(u8::is_ascii_digit) {
            index += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return 0;
    }
    if matches!(bytes.get(index), Some(b'e' | b'E')) {
        let mut probe = index + 1;
        if matches!(bytes.get(probe), Some(b'+' | b'-')) {
            probe += 1;
        }
        if bytes.get(probe).is_some_and(u8::is_ascii_digit) {
            while bytes.get(probe).is_some_and(u8::is_ascii_digit) {
                probe += 1;
            }
            index = probe;
        }
    }
    index
}

/// Reads the number at the start of the text. The error is the function's name.
pub fn stod(text: &str) -> Result<f64, String> {
    let (negative, rest) = signed(text);
    let lowered = rest.to_ascii_lowercase();
    let magnitude = if lowered.starts_with("infinity") || lowered.starts_with("inf") {
        f64::INFINITY
    } else if lowered.starts_with("nan") {
        f64::NAN
    } else {
        let length = literal_length(rest);
        if length == 0 {
            return Err("stod".to_owned());
        }
        rest[..length]
            .parse::<f64>()
            .map_err(|_| "stod".to_owned())?
    };
    Ok(if negative { -magnitude } else { magnitude })
}

/// The spelling of a whole string that `strtod` and `strtof` read completely.
enum Spelling<'a> {
    /// `inf` or `infinity`.
    Infinity,
    /// `nan`.
    NotANumber,
    /// A decimal literal.
    Literal(&'a str),
}

/// Classifies text that must be a single number, with a sign and leading blanks
/// allowed and nothing after it.
fn whole_spelling(text: &str) -> Option<(bool, Spelling<'_>)> {
    let (negative, rest) = signed(text);
    let spelling = if rest.eq_ignore_ascii_case("inf") || rest.eq_ignore_ascii_case("infinity") {
        Spelling::Infinity
    } else if rest.eq_ignore_ascii_case("nan") {
        Spelling::NotANumber
    } else if !rest.is_empty() && literal_length(rest) == rest.len() {
        Spelling::Literal(rest)
    } else {
        return None;
    };
    Some((negative, spelling))
}

/// Reads text that is entirely a number, as `strtod` with a check that it
/// consumed every character; `None` when it is not.
pub fn read_whole_double(text: &str) -> Option<f64> {
    let (negative, spelling) = whole_spelling(text)?;
    let magnitude = match spelling {
        Spelling::Infinity => f64::INFINITY,
        Spelling::NotANumber => f64::NAN,
        Spelling::Literal(literal) => literal.parse::<f64>().ok()?,
    };
    Some(if negative { -magnitude } else { magnitude })
}

/// Reads text that is entirely a number, as `strtof` with a check that it
/// consumed every character; `None` when it is not.
pub fn read_whole_float(text: &str) -> Option<f32> {
    let (negative, spelling) = whole_spelling(text)?;
    let magnitude = match spelling {
        Spelling::Infinity => f32::INFINITY,
        Spelling::NotANumber => f32::NAN,
        Spelling::Literal(literal) => literal.parse::<f32>().ok()?,
    };
    Some(if negative { -magnitude } else { magnitude })
}
