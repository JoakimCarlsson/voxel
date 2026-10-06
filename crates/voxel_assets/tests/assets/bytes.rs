//! Builders of `.vox` file bytes for tests.

/// A growing byte string.
pub type Bytes = Vec<u8>;

/// Attribute pairs of a node.
pub type Dict<'a> = Vec<(&'a str, &'a str)>;

/// Appends a four-character tag.
pub fn put_id(out: &mut Bytes, id: &str) {
    out.extend_from_slice(id.as_bytes());
}

/// Appends a little-endian unsigned integer.
pub fn put_u32(out: &mut Bytes, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

/// Appends a little-endian signed integer.
pub fn put_i32(out: &mut Bytes, value: i32) {
    out.extend_from_slice(&value.to_le_bytes());
}

/// Appends a length-prefixed string.
pub fn put_text(out: &mut Bytes, value: &str) {
    put_u32(out, value.len() as u32);
    out.extend_from_slice(value.as_bytes());
}

/// Appends a dictionary.
pub fn put_dict(out: &mut Bytes, dict: &Dict<'_>) {
    put_u32(out, dict.len() as u32);
    for (key, value) in dict {
        put_text(out, key);
        put_text(out, value);
    }
}

/// Appends a chunk with no children.
pub fn put_chunk(out: &mut Bytes, id: &str, body: &[u8]) {
    put_id(out, id);
    put_u32(out, body.len() as u32);
    put_u32(out, 0);
    out.extend_from_slice(body);
}

/// Appends a `SIZE` chunk.
pub fn put_size(out: &mut Bytes, dims: [u32; 3]) {
    let mut body = Bytes::new();
    for extent in dims {
        put_u32(&mut body, extent);
    }
    put_chunk(out, "SIZE", &body);
}

/// Appends an `XYZI` chunk of `[x, y, z, index]` cells.
pub fn put_voxels(out: &mut Bytes, cells: &[[u8; 4]]) {
    let mut body = Bytes::new();
    put_u32(&mut body, cells.len() as u32);
    for cell in cells {
        body.extend_from_slice(cell);
    }
    put_chunk(out, "XYZI", &body);
}

/// Appends an `RGBA` chunk of one colour repeated.
pub fn put_palette(out: &mut Bytes, color: [u8; 4]) {
    let mut body = Bytes::new();
    for _ in 0..256 {
        body.extend_from_slice(&color);
    }
    put_chunk(out, "RGBA", &body);
}

/// Appends an `RGBA` chunk whose red channel is the entry number.
pub fn put_palette_ramp(out: &mut Bytes) {
    let mut body = Bytes::new();
    for entry in 0..=255_u8 {
        body.extend_from_slice(&[entry, 0, 0, 255]);
    }
    put_chunk(out, "RGBA", &body);
}

/// Appends an `IMAP` chunk.
pub fn put_index_map(out: &mut Bytes) {
    let body: Bytes = (0..256_u32)
        .map(|entry| ((entry + 193) % 256) as u8)
        .collect();
    put_chunk(out, "IMAP", &body);
}

/// Appends a `MATL` chunk.
pub fn put_material(out: &mut Bytes, id: i32, properties: &Dict<'_>) {
    let mut body = Bytes::new();
    put_i32(&mut body, id);
    put_dict(&mut body, properties);
    put_chunk(out, "MATL", &body);
}

/// Appends a transform node.
pub fn put_transform(
    out: &mut Bytes,
    id: i32,
    child: i32,
    name: &str,
    translation: &str,
    rotation: &str,
) {
    let mut body = Bytes::new();
    put_i32(&mut body, id);
    let mut attributes = Dict::new();
    if !name.is_empty() {
        attributes.push(("_name", name));
    }
    put_dict(&mut body, &attributes);
    put_i32(&mut body, child);
    put_i32(&mut body, -1);
    put_i32(&mut body, 0);
    put_i32(&mut body, 1);
    let mut frame = Dict::new();
    if !translation.is_empty() {
        frame.push(("_t", translation));
    }
    if !rotation.is_empty() {
        frame.push(("_r", rotation));
    }
    put_dict(&mut body, &frame);
    put_chunk(out, "nTRN", &body);
}

/// Appends a group node.
pub fn put_group(out: &mut Bytes, id: i32, children: &[i32]) {
    let mut body = Bytes::new();
    put_i32(&mut body, id);
    put_dict(&mut body, &Dict::new());
    put_i32(&mut body, children.len() as i32);
    for child in children {
        put_i32(&mut body, *child);
    }
    put_chunk(out, "nGRP", &body);
}

/// Appends a shape node over one model.
pub fn put_shape(out: &mut Bytes, id: i32, model: i32) {
    let mut body = Bytes::new();
    put_i32(&mut body, id);
    put_dict(&mut body, &Dict::new());
    put_i32(&mut body, 1);
    put_i32(&mut body, model);
    put_dict(&mut body, &Dict::new());
    put_chunk(out, "nSHP", &body);
}

/// Wraps chunks into a file with a `MAIN` chunk.
pub fn wrap(version: u32, magic: &str, children: &[u8]) -> Bytes {
    let mut file = Bytes::new();
    put_id(&mut file, magic);
    put_u32(&mut file, version);
    put_id(&mut file, "MAIN");
    put_u32(&mut file, 0);
    put_u32(&mut file, children.len() as u32);
    file.extend_from_slice(children);
    file
}

/// Wraps chunks into a version 150 file.
pub fn wrap_default(children: &[u8]) -> Bytes {
    wrap(150, "VOX ", children)
}
