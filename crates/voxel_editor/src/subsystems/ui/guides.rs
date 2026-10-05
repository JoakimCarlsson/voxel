//! User-placed interface guides and their text encoding in the project state.

/// A user-placed interface guide on one document.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GuideLine {
    /// The document path the guide belongs to.
    pub document: String,
    /// Whether the guide is a vertical line, at an x position.
    pub vertical: bool,
    /// The position in reference units along the guide's perpendicular axis.
    pub position: f32,
}

/// Encodes a guide as `document;axis;position`, the position with six decimals.
pub fn encode_guide(guide: &GuideLine) -> String {
    format!(
        "{};{};{:.6}",
        guide.document,
        if guide.vertical { "v" } else { "h" },
        guide.position
    )
}

/// Decodes the text produced by [`encode_guide`]; `None` for malformed text or an
/// empty document.
pub fn decode_guide(text: &str) -> Option<GuideLine> {
    let axis = text.rfind(';')?;
    if axis == 0 {
        return None;
    }
    let document = text[..axis].rfind(';')?;
    if axis - document != 2 {
        return None;
    }
    let position = parse_float_prefix(&text[axis + 1..])?;
    let name = &text[..document];
    if name.is_empty() {
        return None;
    }
    Some(GuideLine {
        document: name.to_string(),
        vertical: text.as_bytes().get(document + 1) == Some(&b'v'),
        position,
    })
}

/// Parses the longest numeric prefix after leading whitespace, like `std::stof`.
fn parse_float_prefix(text: &str) -> Option<f32> {
    let trimmed = text.trim_start();
    let mut end = trimmed.len();
    while end > 0 {
        if trimmed.is_char_boundary(end)
            && let Ok(value) = trimmed[..end].parse::<f32>()
        {
            return Some(value);
        }
        end -= 1;
    }
    None
}

/// Decodes a list of encoded guides, dropping those that fail to decode.
pub fn decode_guides(entries: &[String]) -> Vec<GuideLine> {
    entries
        .iter()
        .filter_map(|entry| decode_guide(entry))
        .collect()
}

/// Encodes a list of guides.
pub fn encode_guides(guides: &[GuideLine]) -> Vec<String> {
    guides.iter().map(encode_guide).collect()
}
