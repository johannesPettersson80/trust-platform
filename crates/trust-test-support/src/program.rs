//! Programs that a test writes and then starts.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

/// Writes the shell script `script` to `path` as a program that a test starts.
///
/// A child process writes the file. Linux starts no file that a process has open for writing
/// (`ETXTBSY`, "Text file busy"), and a process that another test starts while this one writes the
/// file would hold it open too, until it runs its own program.
///
/// # Panics
///
/// When the file cannot be written.
pub fn write_program(path: &Path, script: &str) {
    let mut writer = Command::new("/bin/sh")
        .args(["-c", r#"cat > "$0" && chmod 755 "$0""#])
        .arg(path)
        .stdin(Stdio::piped())
        .spawn()
        .expect("a shell that writes the program");
    writer
        .stdin
        .take()
        .expect("the shell's input")
        .write_all(script.as_bytes())
        .expect("the program's text");
    let ended = writer.wait().expect("the shell ends");
    assert!(ended.success(), "{} was not written", path.display());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Specification 22, "Native test and docs-capture lifecycle portability". Catches a program
    /// that Linux refuses as "Text file busy", because a process that another test started holds it
    /// open for writing.
    #[test]
    fn a_written_program_starts_while_other_processes_start() {
        let folder = crate::unique_temp_path("trust-test-support-program");
        std::fs::create_dir_all(&folder).expect("a folder");
        std::thread::scope(|scope| {
            for thread in 0..4 {
                let folder = &folder;
                scope.spawn(move || {
                    for number in 0..25 {
                        let program = folder.join(format!("{thread}-{number}"));
                        write_program(&program, "#!/bin/sh\nexit 7\n");
                        let ended = Command::new(&program).status().expect("the program starts");
                        assert_eq!(ended.code(), Some(7));
                    }
                });
            }
        });
        std::fs::remove_dir_all(&folder).expect("the folder is removed");
    }
}
