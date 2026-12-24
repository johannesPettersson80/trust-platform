//! What a command prints on the standard output (specification 11, "CLI entrypoint"; checklist
//! G323): a reader that closes the pipe ends the output quietly, another write error is still a
//! panic, and every command prints through this module.

use std::io::{self, ErrorKind, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use super::{flush_to, write_now_to, write_to};

/// A writer that takes `room` bytes and then fails with `kind`, as a pipe whose reader has closed
/// it fails with `BrokenPipe`. It counts every write and flush it was asked for.
struct Closing {
    taken: Vec<u8>,
    room: usize,
    kind: ErrorKind,
    asked: usize,
}

impl Closing {
    fn new(room: usize, kind: ErrorKind) -> Self {
        Self {
            taken: Vec::new(),
            room,
            kind,
            asked: 0,
        }
    }
}

impl Write for Closing {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.asked += 1;
        if self.taken.len() >= self.room {
            return Err(io::Error::from(self.kind));
        }
        let take = bytes.len().min(self.room - self.taken.len());
        self.taken.extend_from_slice(&bytes[..take]);
        Ok(take)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.asked += 1;
        if self.taken.len() >= self.room {
            return Err(io::Error::from(self.kind));
        }
        Ok(())
    }
}

#[test]
fn a_line_that_is_needed_at_once_leaves_at_once() {
    // Catches progress that waits in a buffer, and an installation that ends because its window did.
    let closed = AtomicBool::new(false);
    let mut out = Closing::new(usize::MAX, ErrorKind::BrokenPipe);
    write_now_to(&mut out, &closed, format_args!("{{\"part\":1}}"));
    let writes = out.asked;
    assert_eq!(out.taken, b"{\"part\":1}\n");
    write_to(&mut out, &closed, format_args!("{{\"part\":1}}"), true);
    assert_eq!(out.asked, 2 * writes - 1, "only the first line was flushed");
    let mut gone = Closing::new(11, ErrorKind::BrokenPipe);
    write_now_to(&mut gone, &closed, format_args!("{{\"part\":2}}"));
    assert!(
        closed.load(Ordering::Relaxed),
        "the closed pipe is remembered"
    );
    write_now_to(&mut gone, &closed, format_args!("{{\"part\":3}}"));
    assert_eq!(gone.taken, b"{\"part\":2}\n");
}

#[test]
#[should_panic(expected = "failed printing to stdout")]
fn a_line_that_a_full_disk_refuses_at_the_flush_is_an_error() {
    let mut full = Closing::new(11, ErrorKind::StorageFull);
    write_now_to(
        &mut full,
        &AtomicBool::new(false),
        format_args!("{{\"part\":2}}"),
    );
}

#[test]
fn lines_are_printed_whole_with_their_line_end() {
    // Catches a line printed without its line end, or `out!`'s text given one.
    let closed = AtomicBool::new(false);
    let mut out = Closing::new(usize::MAX, ErrorKind::BrokenPipe);
    write_to(&mut out, &closed, format_args!("state={}", "running"), true);
    write_to(&mut out, &closed, format_args!("Name: "), false);
    assert_eq!(out.taken, b"state=running\nName: ");
    assert!(!closed.load(Ordering::Relaxed));
}

#[test]
fn a_reader_that_closes_the_pipe_ends_the_output_quietly() {
    // `trust-runtime discover --json | head -1`: the pipe takes the first line, and its reader
    // closes it. The next line is dropped without a panic, and no later line is even tried. Catches
    // the panic 'failed printing to stdout: Broken pipe (os error 32)' that every printing command
    // raised (26 November 2026), and output written on into the closed pipe.
    let closed = AtomicBool::new(false);
    let mut pipe = Closing::new(6, ErrorKind::BrokenPipe);
    write_to(&mut pipe, &closed, format_args!("first"), true);
    write_to(&mut pipe, &closed, format_args!("second"), true);
    assert!(closed.load(Ordering::Relaxed));
    let asked = pipe.asked;
    write_to(&mut pipe, &closed, format_args!("third"), true);
    assert_eq!(pipe.taken, b"first\n");
    assert_eq!(
        pipe.asked, asked,
        "nothing is written after the reader closed the pipe"
    );
}

#[test]
#[should_panic(expected = "failed printing to stdout")]
fn another_write_error_is_still_a_panic() {
    // A full disk under `trust-runtime ... > file` loses output that someone wants, so it must not
    // pass as quietly as a closed pipe. Catches every write error taken for the end of the output.
    let closed = AtomicBool::new(false);
    let mut full = Closing::new(0, ErrorKind::StorageFull);
    write_to(&mut full, &closed, format_args!("a line"), true);
}

#[test]
fn a_flush_into_a_closed_pipe_is_not_an_error_and_another_is() {
    // A prompt flushes its question before it reads the answer. Catches a closed pipe that fails the
    // command there, and another flush error that is swallowed.
    let closed = AtomicBool::new(false);
    let mut pipe = Closing::new(0, ErrorKind::BrokenPipe);
    flush_to(&mut pipe, &closed).expect("a closed pipe ends the output quietly");
    assert!(closed.load(Ordering::Relaxed));

    let open = AtomicBool::new(false);
    let mut full = Closing::new(0, ErrorKind::StorageFull);
    let error = flush_to(&mut full, &open).expect_err("a full disk is the command's error");
    assert_eq!(error.kind(), ErrorKind::StorageFull);
}

#[test]
fn every_command_prints_through_this_module() {
    // Specification 11, "CLI entrypoint": the rule holds for every command. Catches a `println!` or
    // `print!` in the command line's sources, which would panic on a closed pipe again. Test files
    // may print as they like.
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/bin");
    let mut files = vec![root.join("trust-runtime.rs")];
    collect_sources(&root.join("trust-runtime"), &mut files);
    assert!(
        files.len() > 40,
        "the command line's sources: {}",
        files.len()
    );
    let mut found = Vec::new();
    for file in &files {
        let text = std::fs::read_to_string(file).expect("read a source file");
        for (number, line) in text.lines().enumerate() {
            if prints_with_std(line) {
                found.push(format!(
                    "{}:{}: {}",
                    file.display(),
                    number + 1,
                    line.trim()
                ));
            }
        }
    }
    assert!(
        found.is_empty(),
        "print with outln! or out!:\n{}",
        found.join("\n")
    );
}

/// The `.rs` files under `folder`, test files left out.
fn collect_sources(folder: &Path, files: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(folder).expect("read a source folder") {
        let path = entry.expect("a folder entry").path();
        if path.is_dir() {
            collect_sources(&path, files);
        } else if path.extension().is_some_and(|extension| extension == "rs")
            && !path.to_string_lossy().ends_with("tests.rs")
        {
            files.push(path);
        }
    }
}

/// Whether the code of `line`, before a comment, calls `println!` or `print!` (not `eprintln!` or
/// `eprint!`).
fn prints_with_std(line: &str) -> bool {
    let code = line.split("//").next().unwrap_or_default();
    ["println!", "print!"].iter().any(|name| {
        code.match_indices(name).any(|(at, _)| {
            !code[..at]
                .chars()
                .next_back()
                .is_some_and(|before| before.is_alphanumeric() || before == '_')
        })
    })
}

#[test]
fn the_rule_finds_std_printing_and_nothing_else() {
    // The scan above: catches a scan that misses `println!` or `print!`, or flags `eprintln!`, this
    // module's macros or a comment that names `println!`.
    assert!(prints_with_std(r#"    println!("{payload}");"#));
    assert!(prints_with_std(r#"print!("Name: ");"#));
    assert!(prints_with_std(r#"Some(x) => std::println!("{x}"),"#));
    assert!(!prints_with_std(r#"    eprintln!("Error: {shown}");"#));
    assert!(!prints_with_std(r#"eprint!("> ");"#));
    assert!(!prints_with_std(r#"outln!("{payload}");"#));
    assert!(!prints_with_std(r#"out!("Name: ");"#));
    assert!(!prints_with_std("/// `println!` would panic instead."));
}
