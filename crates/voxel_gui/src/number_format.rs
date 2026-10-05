//! How a number is shown and read back: the small subset of printf formats the
//! editor's value widgets use.

/// A number format: literal text around a number of decimals, such as
/// `"%.3f"`, `"%d"` or `"at %.2f"`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NumberFormat {
    /// The text before the number.
    prefix: String,
    /// The text after the number.
    suffix: String,
    /// How many digits follow the decimal point.
    decimals: usize,
}

impl NumberFormat {
    /// A format with `decimals` digits after the point and no decoration.
    pub fn decimals(decimals: usize) -> Self {
        Self {
            prefix: String::new(),
            suffix: String::new(),
            decimals,
        }
    }

    /// A format without decimals.
    pub fn integer() -> Self {
        Self::decimals(0)
    }

    /// Reads a printf format: an optional literal prefix, one conversion
    /// (`%d`, `%i`, `%u`, `%f` or `%g`, with an optional `.N` precision) and an
    /// optional literal suffix. `%%` stands for a percent sign. A format
    /// without a conversion gives three decimals.
    pub fn parse(printf: &str) -> Self {
        let mut prefix = String::new();
        let mut suffix = String::new();
        let mut decimals = None;
        let mut characters = printf.chars().peekable();
        while let Some(character) = characters.next() {
            let target = if decimals.is_some() {
                &mut suffix
            } else {
                &mut prefix
            };
            if character != '%' {
                target.push(character);
                continue;
            }
            if characters.peek() == Some(&'%') {
                characters.next();
                target.push('%');
                continue;
            }
            if decimals.is_some() {
                target.push('%');
                continue;
            }
            let mut precision = None;
            while let Some(&next) = characters.peek() {
                if next == '.' {
                    characters.next();
                    let mut digits = String::new();
                    while let Some(&digit) = characters.peek() {
                        if !digit.is_ascii_digit() {
                            break;
                        }
                        digits.push(digit);
                        characters.next();
                    }
                    precision = Some(digits.parse::<usize>().unwrap_or(0));
                } else if next.is_ascii_digit() || matches!(next, '-' | '+' | ' ' | '#') {
                    characters.next();
                } else {
                    break;
                }
            }
            decimals = Some(match characters.next() {
                Some('d' | 'i' | 'u') => 0,
                _ => precision.unwrap_or(6),
            });
        }
        Self {
            prefix,
            suffix,
            decimals: decimals.unwrap_or(3),
        }
    }

    /// The format with literal text before the number.
    pub fn with_prefix(mut self, prefix: impl Into<String>) -> Self {
        self.prefix = prefix.into();
        self
    }

    /// The format with literal text after the number.
    pub fn with_suffix(mut self, suffix: impl Into<String>) -> Self {
        self.suffix = suffix.into();
        self
    }

    /// How many digits follow the point.
    pub fn digits(&self) -> usize {
        self.decimals
    }

    /// A value rounded to the format's number of decimals.
    pub fn round(&self, value: f64) -> f64 {
        let scale = 10_f64.powi(self.decimals as i32);
        let rounded = (value * scale).round() / scale;
        if rounded == 0.0 { 0.0 } else { rounded }
    }

    /// The number alone, as it is typed.
    pub fn plain(&self, value: f64) -> String {
        format!("{:.*}", self.decimals, self.round(value))
    }

    /// The number with its literal text, as it is shown.
    pub fn format(&self, value: f64) -> String {
        format!("{}{}{}", self.prefix, self.plain(value), self.suffix)
    }

    /// The number a user typed: the text with the format's literal text and
    /// whitespace removed, or none when it is not a finite number.
    pub fn parse_text(&self, text: &str) -> Option<f64> {
        let trimmed = text.trim();
        let trimmed = trimmed
            .strip_prefix(self.prefix.trim())
            .unwrap_or(trimmed)
            .trim();
        let trimmed = if self.suffix.trim().is_empty() {
            trimmed
        } else {
            trimmed
                .strip_suffix(self.suffix.trim())
                .unwrap_or(trimmed)
                .trim()
        };
        let value: f64 = trimmed.replace(',', ".").parse().ok()?;
        value.is_finite().then_some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Common printf formats give their decimals and literal text.
    #[test]
    fn parses_printf_formats() {
        assert_eq!(NumberFormat::parse("%.3f"), NumberFormat::decimals(3));
        assert_eq!(NumberFormat::parse("%d"), NumberFormat::integer());
        assert_eq!(NumberFormat::parse("%.1f"), NumberFormat::decimals(1));
        let at = NumberFormat::parse("at %.2f");
        assert_eq!(at.format(0.5), "at 0.50");
        let degrees = NumberFormat::parse("%.1f deg");
        assert_eq!(degrees.format(12.34), "12.3 deg");
        assert_eq!(NumberFormat::parse("%.0f%%").format(50.0), "50%");
        assert_eq!(NumberFormat::parse("%f").digits(), 6);
    }

    /// Rounding follows the decimals and never produces negative zero.
    #[test]
    fn rounds_to_decimals() {
        let format = NumberFormat::decimals(2);
        assert_eq!(format.round(1.236), 1.24);
        assert_eq!(format.plain(-0.001), "0.00");
        assert_eq!(NumberFormat::integer().round(2.5), 3.0);
    }

    /// Typed text is read back without the decoration, commas count as points.
    #[test]
    fn reads_typed_text() {
        let format = NumberFormat::parse("%.1f deg");
        assert_eq!(format.parse_text(" 12.5 "), Some(12.5));
        assert_eq!(format.parse_text("12,5 deg"), Some(12.5));
        assert_eq!(format.parse_text("abc"), None);
        assert_eq!(format.parse_text("inf"), None);
        assert_eq!(format.parse_text(""), None);
    }
}
