use std::io::Read;
use std::path::{Component, Path};

/// Reads a source file as text. Files in a legacy encoding stay indexable: only their non-ASCII
/// characters are lost. `None` for unreadable and binary files, such as a video named `clip.ts`.
pub fn read_source(path: &Path) -> Option<String> {
    decode_source(std::fs::read(path).ok()?)
}

/// The start of a source file, for checks that don't need all of it.
pub(crate) fn read_source_prefix(path: &Path, max_bytes: u64) -> Option<String> {
    let mut bytes = Vec::new();
    std::fs::File::open(path).ok()?.take(max_bytes).read_to_end(&mut bytes).ok()?;
    decode_source(bytes)
}

/// `path` names something below the folder it is joined to. `[...slug]` is a normal name.
pub fn is_path_inside(path: &str) -> bool {
    !path.starts_with(['/', '\\'])
        && !path.split('\\').any(|part| part == "..")
        && Path::new(path).components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

/// The text of a source file from its bytes, for contents that don't come from the file system.
pub fn decode_source(bytes: Vec<u8>) -> Option<String> {
    let utf16 = |to_unit: fn([u8; 2]) -> u16| {
        let units = bytes[2..].as_chunks().0.iter().map(|unit| to_unit(*unit));
        char::decode_utf16(units).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)).collect()
    };
    match bytes.as_slice() {
        [0xFF, 0xFE, ..] => return Some(utf16(u16::from_le_bytes)),
        [0xFE, 0xFF, ..] => return Some(utf16(u16::from_be_bytes)),
        _ if bytes.contains(&0) => return None,
        _ => {}
    }
    Some(String::from_utf8(bytes).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_read_in_any_encoding_and_binaries_are_not() {
        assert_eq!(decode_source("日本 = 1".into()).as_deref(), Some("日本 = 1"));
        assert_eq!(decode_source(b"caf\xe9 = 1".to_vec()).as_deref(), Some("caf\u{FFFD} = 1"));
        assert_eq!(decode_source(b"\xff\xfeh\0i\0".to_vec()).as_deref(), Some("hi"));
        assert_eq!(decode_source(b"\xfe\xff\0h\0i".to_vec()).as_deref(), Some("hi"));
        assert_eq!(decode_source(b"\x47\x40\0\x10".to_vec()), None);
    }

    #[test]
    fn only_parent_folders_lead_outside() {
        for inside in ["src/a.ts", "app/api/[...slug]/route.ts", "a..b.ts", "./a.ts"] {
            assert!(is_path_inside(inside), "{inside}");
        }
        for outside in ["../a.ts", "src/../../a.ts", "/etc/passwd", r"..\a.ts", r"src\..\..\a", r"\\host\a"] {
            assert!(!is_path_inside(outside), "{outside}");
        }
    }
}
