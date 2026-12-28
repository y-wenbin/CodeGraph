//! Rattle (`.rt`) is Rust with contracts (`requires`, `ensures`, `decreases`, `invariant`) and `ghost` code, which
//! only a prover reads. Without those, the Rust grammar can parse it.

use std::collections::HashMap;

const CONTRACTS: [&str; 4] = ["requires", "ensures", "decreases", "invariant"];
const MAX_CONTRACT_CHARS: usize = 140;

/// `source` with blanks for the contracts and `ghost` code, so that all else keeps its line and column, and the
/// contracts by the line that they start in.
pub(crate) fn without_proofs(source: &str) -> (String, HashMap<i64, Vec<String>>) {
    let bytes = source.as_bytes();
    let mut out = String::with_capacity(source.len());
    let mut contracts: HashMap<i64, Vec<String>> = HashMap::new();
    let mut line = 1;
    let mut i = 0;
    while i < bytes.len() {
        if let Some(end) = end_of_text(bytes, i) {
            i = end;
            continue;
        }
        let is_start = i == 0 || !is_name_byte(bytes[i - 1]);
        let contract = CONTRACTS.iter().find_map(|word| end_of_contract(bytes, i, word)).filter(|_| is_start);
        let Some(end) = contract.or_else(|| end_of_ghost(bytes, i)).filter(|_| is_start) else {
            i += 1;
            continue;
        };
        let proof = &source[i..end];
        line += newlines(&source[out.len()..i]);
        if contract.is_some() {
            let text = proof.split_whitespace().collect::<Vec<_>>().join(" ");
            contracts.entry(line).or_default().push(text.chars().take(MAX_CONTRACT_CHARS).collect());
        }
        line += newlines(proof);
        out.push_str(&source[out.len()..i]);
        out.extend(proof.bytes().map(|b| if b == b'\n' { '\n' } else { ' ' }));
        i = end;
    }
    out.push_str(&source[out.len()..]);
    (out, contracts)
}

fn newlines(text: &str) -> i64 {
    text.bytes().filter(|b| *b == b'\n').count() as i64
}

fn is_name_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// The end of the comment or string that starts at `start`.
fn end_of_text(bytes: &[u8], start: usize) -> Option<usize> {
    let rest = &bytes[start..];
    let len = if rest.starts_with(b"//") {
        rest.iter().position(|b| *b == b'\n')
    } else if rest.starts_with(b"/*") {
        rest[2..].windows(2).position(|end| end == b"*/").map(|at| at + 4)
    } else if rest.starts_with(b"\"") {
        let mut at = 1;
        while rest.get(at).is_some_and(|b| *b != b'"') {
            at += if rest[at] == b'\\' { 2 } else { 1 };
        }
        Some(at + 1).filter(|end| *end <= rest.len())
    } else {
        return None;
    };
    Some(len.map_or(bytes.len(), |len| start + len))
}

/// The end of `requires { ... }` and the like.
fn end_of_contract(bytes: &[u8], start: usize, word: &str) -> Option<usize> {
    let after = start + word.len();
    if !bytes[start..].starts_with(word.as_bytes()) || bytes.get(after).copied().is_some_and(is_name_byte) {
        return None;
    }
    let open = skip_whitespace(bytes, after);
    end_of_block(bytes, open)
}

/// The end of `ghost { ... }` or of a field such as `ghost room: { ... },`.
fn end_of_ghost(bytes: &[u8], start: usize) -> Option<usize> {
    let after = bytes[start..].strip_prefix(b"ghost")?;
    if !after.first()?.is_ascii_whitespace() {
        return None;
    }
    let start = skip_whitespace(bytes, start + "ghost".len());
    if bytes.get(start) == Some(&b'{') {
        return end_of_block(bytes, start);
    }
    let mut depth = 0;
    for (i, b) in bytes.iter().enumerate().skip(start) {
        match b {
            b'{' => depth += 1,
            // The end of the type around it
            b'}' if depth == 0 => return Some(i),
            b'}' => depth -= 1,
            b',' | b';' if depth == 0 => return Some(i + 1),
            _ => {}
        }
    }
    None
}

fn skip_whitespace(bytes: &[u8], start: usize) -> usize {
    start + bytes.iter().skip(start).take_while(|b| b.is_ascii_whitespace()).count()
}

/// The end of the block that opens at `open`. `None` without one.
fn end_of_block(bytes: &[u8], open: usize) -> Option<usize> {
    let mut depth = 0;
    for (i, b) in bytes.iter().enumerate().skip(open) {
        match b {
            b'{' => depth += 1,
            b'}' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return (*b == b'}').then_some(i + 1);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proofs_are_blank_and_contracts_keep_their_line() {
        let source = "fn a() -> &str\nrequires { x }\n{ \"requires { \\\n } \" }\n// ensures { y }\n\
            fn b()\nensures\n  { é { } }\n{ ghost { z } }\nstruct C { ghost d: { e, f }, g: u8, ghost h: u8 }\n";
        let (code, contracts) = without_proofs(source);
        assert_eq!(code.lines().count(), source.lines().count());
        assert_eq!(code.lines().next_back().unwrap().replace(' ', ""), "structC{g:u8,}");
        assert!(code.contains("\"requires {") && code.contains("// ensures { y }") && !code.contains("ghost"), "{code}");
        assert_eq!(contracts.len(), 2);
        assert_eq!(contracts[&2], ["requires { x }"]);
        assert_eq!(contracts[&7], ["ensures { é { } }"]);
    }
}
