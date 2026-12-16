//! Publishes the dictation state to a file in the app data directory, so other
//! programs (status bars, Stream Deck keys, screen-edge indicators) can show
//! whether Handy is recording without parsing the log.
//!
//! The file holds one line: `idle`, `recording` or `transcribing`. It is
//! replaced atomically (write to a temporary file, then rename), so a reader
//! never sees a partial value and file watchers get one event per change.
//! Handy writes `idle` at startup, which clears a stale value left by a crash.

use crate::tray::TrayIconState;
use log::warn;
use std::io;
use std::path::Path;
use tauri::AppHandle;

pub const FILE_NAME: &str = "recording_state";

pub fn label(state: TrayIconState) -> &'static str {
    match state {
        TrayIconState::Idle => "idle",
        TrayIconState::Recording => "recording",
        TrayIconState::Transcribing => "transcribing",
    }
}

fn write_state(dir: &Path, value: &str) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(".{FILE_NAME}.tmp"));
    let target = dir.join(FILE_NAME);
    let contents = format!("{value}\n");
    std::fs::write(&tmp, &contents)?;
    if let Err(err) = std::fs::rename(&tmp, &target) {
        // On Windows the rename fails while another program has the file
        // open. Write it in place, so the state is current even if a reader
        // could briefly see a partial line.
        let _ = std::fs::remove_file(&tmp);
        std::fs::write(&target, &contents).map_err(|_| err)?;
    }
    Ok(())
}

/// Writes the state file. Failures are logged and otherwise ignored: the file
/// is a convenience for other programs and must never affect dictation.
pub fn publish(app: &AppHandle, state: TrayIconState) {
    let dir = match crate::portable::app_data_dir(app) {
        Ok(dir) => dir,
        Err(err) => {
            warn!("recording state: no app data directory: {err}");
            return;
        }
    };
    if let Err(err) = write_state(&dir, label(state)) {
        warn!("recording state: failed to write {}: {err}", FILE_NAME);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_one_line_and_replaces_it() {
        let dir = tempfile::tempdir().unwrap();
        write_state(dir.path(), label(TrayIconState::Recording)).unwrap();
        let path = dir.path().join(FILE_NAME);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "recording\n");

        write_state(dir.path(), label(TrayIconState::Idle)).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "idle\n");

        // Only the state file remains; the temporary file was renamed away.
        let names: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names, vec![std::ffi::OsString::from(FILE_NAME)]);
    }

    #[test]
    fn creates_a_missing_directory() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("not-yet");
        write_state(&nested, label(TrayIconState::Transcribing)).unwrap();
        assert_eq!(
            std::fs::read_to_string(nested.join(FILE_NAME)).unwrap(),
            "transcribing\n"
        );
    }
}
