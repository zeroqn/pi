//! The one log the client owns: where fd 2 goes while it draws.
//!
//! A TUI owns the screen, so a panic message or a library's warning written to
//! stderr lands on top of a frame and is gone the moment the next one paints.
//! On macOS stderr noise from the platform is real and constant, so fd 2 is
//! pointed at this file instead. Nothing rotates it: it starts over once it
//! outgrows its cap, which only costs messages from sessions long gone.

use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::Path;

const STDERR_LOG_FILE_NAME: &str = "stderr.log";

fn open_append(path: &Path) -> io::Result<File> {
    OpenOptions::new().create(true).append(true).open(path)
}

pub fn open_stderr_log(dir: &Path, max_bytes: u64) -> io::Result<File> {
    fs::create_dir_all(dir)?;
    let file = open_append(&dir.join(STDERR_LOG_FILE_NAME))?;
    if file.metadata()?.len() > max_bytes {
        file.set_len(0)?;
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    fn temp_dir() -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "pi-storage-log-{}-{}",
            std::process::id(),
            crate::random_token()
        ))
    }

    #[test]
    fn a_cap_starts_the_file_over() {
        let dir = temp_dir();
        let mut log = open_stderr_log(&dir, 8).unwrap();
        log.write_all(b"0123456789").unwrap();
        drop(log);

        let _log = open_stderr_log(&dir, 8).unwrap();
        assert_eq!(
            fs::read(dir.join(STDERR_LOG_FILE_NAME)).unwrap().len(),
            0,
            "a file over its cap must not keep growing"
        );
    }

    #[test]
    fn a_short_file_is_appended_to() {
        let dir = temp_dir();
        open_stderr_log(&dir, 1024)
            .unwrap()
            .write_all(b"first")
            .unwrap();
        open_stderr_log(&dir, 1024)
            .unwrap()
            .write_all(b"second")
            .unwrap();
        let data = fs::read_to_string(dir.join(STDERR_LOG_FILE_NAME)).unwrap();
        assert_eq!(data, "firstsecond");
    }
}
