//! Atomic single-file replacement and leftover cleanup for portable Windows `.exe` updates,
//! paired with `nsh_core::restart` for clean process handoff.
use std::{fs, io, io::Write, path::Path, process, thread, time::Duration};

const OLD_PREFIX: &str = ".nsh-updater-old-";

/// Atomically swaps a standalone Windows `.exe` without touching any sibling files in its parent
/// folder (safe even if the user placed `luma.exe` directly on Desktop or in Downloads).
fn swap_portable_exe(exe: &Path, bytes: &[u8]) -> io::Result<()> {
    let name = exe
        .file_name()
        .ok_or_else(|| io::Error::other("executable has no file name"))?
        .to_string_lossy();
    let pid = process::id();
    let staged = exe.with_file_name(format!(".nsh-updater-new-{pid}-{name}"));
    let backup = exe.with_file_name(format!("{OLD_PREFIX}{pid}-{name}"));

    let result = (|| {
        let mut file = fs::File::create_new(&staged)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);

        fs::rename(exe, &backup)?;
        if let Err(err) = fs::rename(&staged, exe) {
            let _ = fs::rename(&backup, exe);
            return Err(err);
        }
        // Best-effort immediate removal; Windows keeps the renamed running image locked
        // until exit, so `clean_leftovers()` removes it on the restarted run.
        let _ = fs::remove_file(&backup);
        Ok(())
    })();

    if result.is_err() {
        let _ = fs::remove_file(&staged);
    }
    result
}

/// Installs a verified portable Windows `.exe` payload and prepares `nsh_core::restart`.
pub(super) fn install_verified(_app_id: &str, bytes: &[u8]) -> Result<(), String> {
    nsh_core::restart::remember_program();
    if !bytes.starts_with(b"MZ") {
        return Err("downloaded update is not a Windows executable".into());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    swap_portable_exe(&exe, bytes).map_err(|e| e.to_string())
}

/// Removes previous-run `.nsh-updater-old-*` leftovers and legacy v0.1.x `.old`/`.new` files.
pub fn clean_leftovers(_app_id: &str) {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(parent) = exe.parent() else {
        return;
    };
    let Some(exe_name) = exe.file_name().map(|n| n.to_string_lossy().into_owned()) else {
        return;
    };

    // Legacy v0.1.x Luma updater leftovers (`luma.exe.old` / `luma.exe.new`).
    for suffix in ["old", "new"] {
        let legacy = exe.with_file_name(format!("{exe_name}.{suffix}"));
        if legacy.exists() {
            for _ in 0..8 {
                if fs::remove_file(&legacy).is_ok() {
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
        }
    }

    let Ok(entries) = fs::read_dir(parent) else {
        return;
    };
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let name = file_name.to_string_lossy();
        if name.starts_with(OLD_PREFIX) && name.ends_with(&exe_name) {
            let path = entry.path();
            for _ in 0..8 {
                if fs::remove_file(&path).is_ok() {
                    break;
                }
                thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portable_swap_replaces_exe_and_preserves_siblings() {
        let tmp = std::env::temp_dir().join(format!("luma-swap-{}", process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let exe = tmp.join("luma.exe");
        let sibling = tmp.join("keep-me.txt");
        fs::write(&exe, b"MZ-old").unwrap();
        fs::write(&sibling, b"untouched").unwrap();

        swap_portable_exe(&exe, b"MZ-new").unwrap();

        assert_eq!(fs::read(&exe).unwrap(), b"MZ-new");
        assert_eq!(fs::read(&sibling).unwrap(), b"untouched");
        let _ = fs::remove_dir_all(&tmp);
    }
}
