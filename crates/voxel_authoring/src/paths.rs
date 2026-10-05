//! Path arithmetic with the semantics of the C++ standard library's path
//! functions, so printed paths read the same as they always did.

use std::path::{Component, Path, PathBuf};

/// A path as text with forward slashes.
pub fn generic(path: &Path) -> String {
    let text = path.to_string_lossy().into_owned();
    if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text
    }
}

/// Removes `.` and `..` elements and repeated separators without touching the
/// file system, as `std::filesystem::path::lexically_normal` does: a path that
/// ends in a directory keeps its trailing separator and an empty result is `.`.
pub fn lexically_normal(path: &Path) -> PathBuf {
    let text = path.to_string_lossy().into_owned();
    if text.is_empty() {
        return PathBuf::new();
    }
    let rooted = path.has_root();
    let prefix: String = match path.components().next() {
        Some(Component::Prefix(prefix)) => prefix.as_os_str().to_string_lossy().into_owned(),
        _ => String::new(),
    };
    let body = text.strip_prefix(prefix.as_str()).unwrap_or(&text);
    let elements: Vec<&str> = body.split(['/', '\\']).collect();
    let last = elements.len().saturating_sub(1);
    let mut kept: Vec<&str> = Vec::new();
    let mut trailing = false;
    for (index, element) in elements.iter().enumerate() {
        let is_last = index == last;
        match *element {
            "" => {
                if is_last && index > 0 {
                    trailing = true;
                }
            }
            "." => {
                if is_last {
                    trailing = true;
                }
            }
            ".." => {
                if kept.last().is_some_and(|top| *top != "..") {
                    kept.pop();
                    if is_last {
                        trailing = true;
                    }
                } else if !rooted {
                    kept.push("..");
                }
            }
            name => kept.push(name),
        }
    }
    let mut result = prefix;
    if rooted {
        result.push('/');
    }
    result.push_str(&kept.join("/"));
    if trailing && !kept.is_empty() {
        result.push('/');
    }
    if result.is_empty() {
        result.push('.');
    }
    PathBuf::from(result)
}

/// Makes a path absolute against the working directory without normalising it.
pub fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Resolves symbolic links in the longest existing prefix of a path and appends
/// the rest, normalised.
pub fn weakly_canonical(path: &Path) -> PathBuf {
    let full = absolute(path);
    let mut existing = full.clone();
    let mut rest: Vec<std::ffi::OsString> = Vec::new();
    loop {
        if let Ok(resolved) = std::fs::canonicalize(&existing) {
            let mut result = resolved;
            for part in rest.iter().rev() {
                result.push(part);
            }
            return lexically_normal(&result);
        }
        let Some(name) = existing.file_name().map(std::ffi::OsStr::to_os_string) else {
            return lexically_normal(&full);
        };
        rest.push(name);
        if !existing.pop() {
            return lexically_normal(&full);
        }
    }
}

/// Expresses a path relative to a base without touching the file system; `None`
/// when no relative form exists.
fn lexically_relative(path: &Path, base: &Path) -> Option<PathBuf> {
    let mut left = path.components().peekable();
    let mut right = base.components().peekable();
    while let (Some(a), Some(b)) = (left.peek(), right.peek()) {
        if a != b {
            break;
        }
        left.next();
        right.next();
    }
    let mut result = PathBuf::new();
    for component in right {
        match component {
            Component::Normal(_) => result.push(".."),
            Component::CurDir => {}
            _ => return None,
        }
    }
    for component in left {
        result.push(component.as_os_str());
    }
    if result.as_os_str().is_empty() {
        result.push(".");
    }
    Some(result)
}

/// Expresses a path relative to a base after resolving both, as
/// `std::filesystem::relative` does; `None` when no relative form exists.
pub fn relative_to(path: &Path, base: &Path) -> Option<PathBuf> {
    lexically_relative(&weakly_canonical(path), &weakly_canonical(base))
}

/// The extension of a path with its dot, or empty.
pub fn extension_text(path: &Path) -> String {
    path.extension().map_or_else(String::new, |extension| {
        format!(".{}", extension.to_string_lossy())
    })
}
