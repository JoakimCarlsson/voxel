//! Number parsing that accepts what the C library's `strtol`, `strtoul` and
//! `strtof` accept: leading white space and trailing text after the number.

use crate::error::Error;

/// Reports whether a byte is white space to the C locale.
fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r')
}

/// Drops leading white space.
fn trim_start(text: &[u8]) -> &[u8] {
    let spaces = text.iter().take_while(|&&byte| is_space(byte)).count();
    text.get(spaces..).unwrap_or_default()
}

/// Splits an optional sign off the front; the flag is true for a minus.
fn split_sign(text: &[u8]) -> (bool, &[u8]) {
    match text.split_first() {
        Some((b'-', rest)) => (true, rest),
        Some((b'+', rest)) => (false, rest),
        _ => (false, text),
    }
}

/// The leading ASCII digits of `text`.
fn digits_of(text: &[u8]) -> &[u8] {
    let count = text.iter().take_while(|byte| byte.is_ascii_digit()).count();
    text.get(..count).unwrap_or_default()
}

/// Parses decimal digits into a magnitude, failing when it overflows.
fn magnitude(digits: &[u8]) -> Result<u64, Error> {
    if digits.is_empty() {
        return Err(Error::InvalidNumber);
    }
    digits.iter().try_fold(0_u64, |value, &digit| {
        value
            .checked_mul(10)
            .and_then(|scaled| scaled.checked_add(u64::from(digit - b'0')))
            .ok_or(Error::NumberOutOfRange)
    })
}

/// Parses a signed decimal integer prefix, like `std::stol` on a 64-bit `long`.
pub(crate) fn parse_signed(text: &[u8]) -> Result<i64, Error> {
    let (negative, rest) = split_sign(trim_start(text));
    let value = magnitude(digits_of(rest))?;
    if negative {
        0_i64
            .checked_sub_unsigned(value)
            .ok_or(Error::NumberOutOfRange)
    } else {
        i64::try_from(value).map_err(|_| Error::NumberOutOfRange)
    }
}

/// Parses an unsigned decimal integer prefix, like `std::stoul` on a 64-bit
/// `unsigned long`: a minus sign negates the value modulo 2^64.
pub(crate) fn parse_unsigned(text: &[u8]) -> Result<u64, Error> {
    let (negative, rest) = split_sign(trim_start(text));
    let value = magnitude(digits_of(rest))?;
    Ok(if negative {
        value.wrapping_neg()
    } else {
        value
    })
}

/// The length of the longest decimal floating point number at the start of
/// `text`, or zero when there is none.
fn decimal_length(text: &[u8]) -> usize {
    let whole = digits_of(text).len();
    let fraction = match text.get(whole..).and_then(<[u8]>::split_first) {
        Some((b'.', rest)) => digits_of(rest).len(),
        _ => 0,
    };
    let has_point = text.get(whole) == Some(&b'.');
    if whole + fraction == 0 {
        return 0;
    }
    let mantissa = whole + usize::from(has_point) + fraction;
    let tail = text.get(mantissa..).unwrap_or_default();
    match tail.split_first() {
        Some((b'e' | b'E', rest)) => {
            let (_, unsigned) = split_sign(rest);
            let sign_length = rest.len() - unsigned.len();
            let exponent = digits_of(unsigned).len();
            if exponent == 0 {
                mantissa
            } else {
                mantissa + 1 + sign_length + exponent
            }
        }
        _ => mantissa,
    }
}

/// Parses a hexadecimal floating point number such as `0x1.8p3`, or returns
/// `None` when `text` does not start with one. Mantissas beyond 15 hex digits
/// lose their low digits.
fn parse_hex_float(text: &[u8]) -> Option<f64> {
    let rest = text
        .strip_prefix(b"0x")
        .or_else(|| text.strip_prefix(b"0X"))?;
    let whole = rest
        .iter()
        .take_while(|byte| byte.is_ascii_hexdigit())
        .count();
    let after = rest.get(whole..).unwrap_or_default();
    let fraction_part = after.strip_prefix(b".").unwrap_or_default();
    let fraction = fraction_part
        .iter()
        .take_while(|byte| byte.is_ascii_hexdigit())
        .count();
    if whole + fraction == 0 {
        return None;
    }
    let mut mantissa = 0_u64;
    let mut exponent = 0_i32;
    let digits = rest
        .iter()
        .take(whole)
        .chain(fraction_part.iter().take(fraction));
    for (position, &digit) in digits.enumerate() {
        let value = u64::from(char::from(digit).to_digit(16)?);
        if mantissa >> 56 == 0 {
            mantissa = mantissa << 4 | value;
            if position >= whole {
                exponent -= 4;
            }
        } else if position < whole {
            exponent += 4;
        }
    }
    let tail = if fraction > 0 || after.starts_with(b".") {
        after.get(1 + fraction..).unwrap_or_default()
    } else {
        after
    };
    if let Some((b'p' | b'P', exponent_text)) = tail.split_first() {
        let (negative, unsigned) = split_sign(exponent_text);
        let exponent_digits = digits_of(unsigned);
        if !exponent_digits.is_empty() {
            let power = exponent_digits.iter().fold(0_i32, |power, &digit| {
                power
                    .saturating_mul(10)
                    .saturating_add(i32::from(digit - b'0'))
            });
            exponent = exponent.saturating_add(if negative { -power } else { power });
        }
    }
    Some(mantissa as f64 * 2.0_f64.powi(exponent.clamp(-4000, 4000)))
}

/// Reports whether `text` starts with `word`, ignoring ASCII case.
fn starts_with_word(text: &[u8], word: &str) -> bool {
    text.get(..word.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(word.as_bytes()))
}

/// Parses a floating point prefix, like `std::stof`: a number that overflows
/// `f32` is out of range, and infinity and not-a-number are accepted by name.
pub(crate) fn parse_float(text: &[u8]) -> Result<f32, Error> {
    let (negative, rest) = split_sign(trim_start(text));
    let magnitude = if starts_with_word(rest, "inf") {
        f32::INFINITY
    } else if starts_with_word(rest, "nan") {
        f32::NAN
    } else if let Some(hex) = parse_hex_float(rest) {
        let value = hex as f32;
        if value.is_infinite() {
            return Err(Error::NumberOutOfRange);
        }
        value
    } else {
        let length = decimal_length(rest);
        if length == 0 {
            return Err(Error::InvalidNumber);
        }
        let literal = rest
            .get(..length)
            .and_then(|slice| std::str::from_utf8(slice).ok())
            .ok_or(Error::InvalidNumber)?;
        let value: f32 = literal.parse().map_err(|_| Error::InvalidNumber)?;
        if value.is_infinite() {
            return Err(Error::NumberOutOfRange);
        }
        value
    };
    Ok(if negative { -magnitude } else { magnitude })
}
