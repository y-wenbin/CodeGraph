use anyhow::{anyhow, Context, Result};
use serde::{de::DeserializeOwned, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// Reads a JSON state file. A missing or damaged file counts as empty.
pub fn read_state<T: DeserializeOwned + Default>(path: &Path) -> T {
    fs::read(path).ok().and_then(|raw| serde_json::from_slice(&raw).ok()).unwrap_or_default()
}

/// Changes a JSON state file that several CodeGraph processes share. `change` returns its result, and
/// whether the file has to be written.
pub fn update_state<T, R>(path: &Path, change: impl FnOnce(&mut T) -> (R, bool)) -> Result<R>
where
    T: DeserializeOwned + Default + Serialize,
{
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    // A separate file, because the state file itself is replaced. Unlocked when `lock` is dropped.
    // NFS only locks files that are open for writing. Elsewhere reading is enough, so a file that
    // `sudo codegraph` created works as well.
    let lock_path = with_suffix(path, "lock");
    let lock = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock_path)
        .or_else(|e| File::open(&lock_path).map_err(|_| e))?;
    match lock.lock() {
        // Some network drives have no locks
        Err(e) if e.kind() != ErrorKind::Unsupported => {
            return Err(anyhow!(e).context(format!("could not lock {}", path.display())));
        }
        _ => {}
    }

    let mut state = read_for_update(path)?;
    let (result, is_changed) = change(&mut state);
    if is_changed {
        let new = with_suffix(path, "tmp");
        fs::write(&new, serde_json::to_string_pretty(&state)?)?;
        fs::rename(&new, path)?;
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
    eprintln!("[codegraph] {} is damaged. It was moved to {}", path.display(), backup.display());
    Ok(T::default())
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".");
    name.push(suffix);
    name.into()
}
