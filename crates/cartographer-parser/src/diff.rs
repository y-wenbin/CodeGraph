//! Reads what `git log -p` and `git diff` print.

/// A part of a diff: the lines it has in the new file, and how many of its lines are still to come.
#[derive(Default)]
pub(crate) struct Hunk {
    pub start: i64,
    pub end: i64,
    old_left: i64,
    new_left: i64,
}

impl Hunk {
    /// From `@@ -old_start,old_count +new_start,new_count @@`, where a count of 1 is left out.
    pub fn from_header(line: &str) -> Option<Self> {
        let mut ranges = line.strip_prefix("@@ -")?.split(' ').map(|range| {
            let (start, count) = range.split_once(',').unwrap_or((range, "1"));
            // `+4` is a number too
            Some((start.parse::<i64>().ok()?, count.parse::<i64>().ok()?))
        });
        let ((_, old_left), (start, new_left)) = (ranges.next()??, ranges.next()??);
        let start = start.max(1);
        Some(Self { start, end: start + (new_left - 1).max(0), old_left, new_left })
    }

    /// Whether `line` is the next one of this hunk.
    pub fn takes(&mut self, line: &str) -> bool {
        if self.old_left <= 0 && self.new_left <= 0 {
            return false;
        }
        match line.as_bytes().first() {
            Some(b'-') => self.old_left -= 1,
            Some(b'+') => self.new_left -= 1,
            // "\ No newline at end of file"
            Some(b'\\') => {}
            _ => {
                self.old_left -= 1;
                self.new_left -= 1;
            }
        }
        true
    }
}

/// The path after `+++ ` in a diff: `b/name`, with a tab behind a name that has spaces, or in quotes.
/// `None` for a deleted file.
pub(crate) fn changed_file(header: &str) -> Option<String> {
    let Some(quoted) = header.strip_prefix('"') else {
        return header.trim_end_matches('\t').strip_prefix("b/").map(str::to_string);
    };
    let mut path = Vec::new();
    let mut bytes = quoted.bytes();
    loop {
        match bytes.next()? {
            b'"' => break,
            b'\\' => path.push(match bytes.next()? {
                b'a' => 7,
                b'b' => 8,
                b't' => b'\t',
                b'n' => b'\n',
                b'v' => 11,
                b'f' => 12,
                b'r' => b'\r',
                digit @ b'0'..=b'3' => {
                    let mut octal = || bytes.next().map(|b| b.wrapping_sub(b'0'));
                    (digit - b'0') * 64 + octal()? * 8 + octal()?
                }
                other => other,
            }),
            byte => path.push(byte),
        }
    }
    String::from_utf8_lossy(&path).strip_prefix("b/").map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_in_a_diff_are_read_as_git_writes_them() {
        for (header, path) in [
            ("b/a.ts", Some("a.ts")),
            ("b/a b.ts\t", Some("a b.ts")),
            (r#""b/quo\"te\ttab\\n.ts""#, Some("quo\"te\ttab\\n.ts")),
            (r#""b/\303\274.ts""#, Some("ü.ts")),
            ("/dev/null", None),
            (r#""b/open"#, None),
        ] {
            assert_eq!(changed_file(header).as_deref(), path, "{header}");
        }
    }

    #[test]
    fn a_hunk_ends_after_the_lines_it_counts() {
        let mut hunk = Hunk::from_header("@@ -3 +4,2 @@ fn a()").unwrap();
        assert_eq!((hunk.start, hunk.end), (4, 5));
        for line in ["--- a/x", "\\ No newline at end of file", "+++ b/x", "+@@ -1 +1 @@"] {
            assert!(hunk.takes(line), "{line}");
        }
        assert!(!hunk.takes("+++ b/x"));
        let deleted = Hunk::from_header("@@ -1,9 +0,0 @@").unwrap();
        assert_eq!((deleted.start, deleted.end, deleted.old_left), (1, 1, 9));
        assert!(Hunk::from_header("@@ text").is_none());
    }
}
