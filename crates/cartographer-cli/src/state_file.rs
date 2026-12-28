use anyhow::{anyhow, Context, Result};
use cartographer_graph::{lock_file, replace_file, with_suffix};
use serde::{de::DeserializeOwned, Serialize};
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

/// Reads a JSON state file. A missing or damaged file counts as empty.
pub fn read_state<T: DeserializeOwned + Default>(path: &Path) -> T {
    fs::read(path).ok().and_then(|raw| serde_json::from_slice(&raw).ok()).unwrap_or_default()
}

/// Changes a JSON state file that several processes of The Cartographer share. `change` returns its result, and
/// whether the file has to be written.
pub fn update_state<T, R>(path: &Path, change: impl FnOnce(&mut T) -> (R, bool)) -> Result<R>
where
    T: DeserializeOwned + Default + Serialize,
{
    let _lock = lock_file(&with_suffix(path, "lock"))?;
    let mut state = read_for_update(path)?;
    let (result, is_changed) = change(&mut state);
    if is_changed {
        replace_file(path, &serde_json::to_string_pretty(&state)?)?;
    }
    Ok(result)
}

/// Unlike [`read_state`], never takes a file for empty that is about to be overwritten.
fn read_for_update<T: DeserializeOwned + Default>(path: &Path) -> Result<T> {
    let raw = match fs::read(path) {
        Ok(raw) => raw,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(T::default()),
        Err(e) => return Err(anyhow!(e).context(format!("could not read {}", path.display()))),
    };
    if let Ok(state) = serde_json::from_slice(&raw) {
        return Ok(state);
    }
    let backup = with_suffix(path, "bak");
    fs::rename(path, &backup).with_context(|| format!("could not move {}", path.display()))?;
    eprintln!("[the-cartographer] {} is damaged. It was moved to {}", path.display(), backup.display());
    Ok(T::default())
}
