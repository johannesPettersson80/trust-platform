//! The example `codesys_frame_reader` (specification 02 §1, §4.2 and §4.4, specification 08 §1;
//! docs/IEC_DEVIATIONS.md DEV-039): the values of its README, which its CODESYS-style program
//! computes through a `POINTER TO BYTE`. The first tests build a copy of the example with the
//! toolchain at `TRUST_TOOLCHAIN` and the conversion rules of the project's own `trust-lsp.toml`,
//! as `trust-runtime build` does, and run it scan by scan at its task's 50 ms; the last two run the
//! README's `trust-runtime ctl` steps on the real runtime, at 1x. The repository is never written.

#[path = "support/runtime_process.rs"]
mod runtime_process;
mod rust_pous_support;

use std::path::Path;

use runtime_process::{ExampleRuntime, Runtime, WAIT};
use rust_pous_support::{built_from, example_copy, project_sources};
use trust_runtime::error::RuntimeError;
use trust_runtime::io::IoAddress;
use trust_runtime::native::{conversion_profile, load, HostCode, NativeProgram, NoHooks};
use trust_runtime::stdlib::conversions::ConversionProfile;
use trust_runtime::value::{Duration, Value};

/// The task's interval, in milliseconds.
const INTERVAL_MS: i64 = 50;

/// What the README reads of the program: `xFramePresent`, `xwErrors`, `uxCount`, `uxChecksum`,
/// `byLast`, `xFrameOk` and `xLineLost`.
const OUTPUTS: [&str; 7] = [
    "P1.XFRAMEPRESENT",
    "P1.XWERRORS",
    "P1.UXCOUNT",
    "P1.UXCHECKSUM",
    "P1.BYLAST",
    "P1.XFRAMEOK",
    "P1.XLINELOST",
];

/// The values of [`OUTPUTS`], in their types: the Booleans, the address-width bit string
/// `__XWORD` as a 64-bit one, the unsigned `__UXINT` as a 64-bit one and the byte.
fn state(
    present: bool,
    errors: u64,
    count: u64,
    checksum: u64,
    last: u8,
    ok: bool,
    lost: bool,
) -> [Value; 7] {
    [
        Value::Bool(present),
        Value::LWord(errors),
        Value::ULInt(count),
        Value::ULInt(checksum),
        Value::Byte(last),
        Value::Bool(ok),
        Value::Bool(lost),
    ]
}

/// Builds the project in `root` as `trust-runtime build` does, under the rules its settings name,
/// loads it, cold starts it and gives it to `test`. A toolchain without cargo and SDK sources
/// builds nothing, and `test` does not run.
fn with_program(root: &Path, test: impl FnOnce(&mut NativeProgram<'_, HostCode>)) {
    let profile = conversion_profile(root).expect("the project's settings");
    assert_eq!(
        profile,
        ConversionProfile::Codesys,
        "the example's trust-lsp.toml selects the CODESYS profile, which its `ADR(abyRx)` needs"
    );
    let Some((built, device)) = built_from(root, &project_sources(root), profile) else {
        return;
    };
    let mut program = load(&built.image, &device).expect("the image loads");
    program.cold_start(Duration::ZERO).expect("the cold start");
    test(&mut program);
}

/// Scans every 50 ms from `*time` up to `until` ms, the scan at `until` included.
fn run_to(program: &mut NativeProgram<'_, HostCode>, time: &mut i64, until: i64) {
    while *time <= until {
        program
            .scan(Duration::from_millis(*time), &mut NoHooks)
            .expect("the scan runs");
        *time += INTERVAL_MS;
    }
}

/// Puts `line` at `%IW0`, what the simulated line delivers, as `ctl io-write` does.
fn line_in(program: &mut NativeProgram<'_, HostCode>, line: u16) {
    let address = IoAddress::parse("%IW0").expect("the address");
    program
        .write_address(&address, Value::Word(line))
        .expect("%IW0 is in the input image");
}

/// The outputs of the program now.
fn outputs(program: &NativeProgram<'_, HostCode>) -> [Value; 7] {
    OUTPUTS.map(|name| program.value(name).expect(name))
}

/// Replaces `from` by `to` in the source `file` of the copy at `root`, which must hold it.
fn edit(root: &Path, file: &str, from: &str, to: &str) {
    let path = root.join("src").join(file);
    let text = std::fs::read_to_string(&path).expect("the source");
    assert!(text.contains(from), "{file} holds {from:?}");
    std::fs::write(&path, text.replacen(from, to, 1)).expect("the edited source");
}

/// The README's step by step, worked from the program. The line delivers the frame 16#02, 3, 10,
/// 20, 30, 63: the start byte, three data bytes and the check byte. The bytes before the check
/// byte, from the last data byte back to the length byte, are 30, 20, 10 and 3, which add up to 63,
/// the check byte, so the frame is whole: `xwErrors` 0, `uxCount` 3, `uxChecksum` 63 and `byLast`
/// 30. With one bit changed on the line (`line` 2) 20 becomes 21 (16#14 XOR 16#01 = 16#15): the
/// bytes add up to 64, which is not 63, so the check fails, bit 3, `xwErrors` 8. Cut short (`line`
/// 3), the line delivers 5 bytes, and 3 data bytes need 3 + 3 = 6: bit 2, `xwErrors` 4, and the
/// reader reads no further, so `uxChecksum` and `byLast` stay 0. A silent line is no frame: the
/// pointer is 0, `xFramePresent` is FALSE and `xwErrors` is bit 0, 1. The timer runs from the first
/// scan of a silent line, at 0 ms, and gives `xLineLost` when it has run 2 s: not at 1,950 ms, at
/// 2,000 ms; it stops with the first frame and runs again from the scan that is silent again.
/// Catches a pointer that does not reach back from the check byte (the first `pCheck[-1]` would stop
/// the scan), a check byte read one place off, a length not checked against the bytes delivered, a
/// `p = 0` taken as a number, and a line watchdog that fires early, late or not again.
#[test]
fn each_frame_is_read_through_a_pointer_and_a_silent_line_is_timed_out() {
    let root = example_copy("codesys_frame_reader");
    with_program(&root, |program| {
        let mut time = 0;
        run_to(program, &mut time, 1_950);
        assert_eq!(
            outputs(program),
            state(false, 1, 0, 0, 0, false, false),
            "silent for 1.95 s"
        );
        run_to(program, &mut time, 2_000);
        assert_eq!(
            outputs(program),
            state(false, 1, 0, 0, 0, false, true),
            "silent for 2 s"
        );
        for (line, expected) in [
            (1, state(true, 0, 3, 63, 30, true, false)),
            (2, state(true, 8, 3, 64, 30, false, false)),
            (3, state(true, 4, 3, 0, 0, false, false)),
        ] {
            line_in(program, line);
            let next = time;
            run_to(program, &mut time, next);
            assert_eq!(outputs(program), expected, "line {line}");
        }
        line_in(program, 0);
        let silent_from = time;
        run_to(program, &mut time, silent_from + 1_950);
        assert_eq!(
            outputs(program),
            state(false, 1, 0, 0, 0, false, false),
            "silent again for 1.95 s"
        );
        run_to(program, &mut time, silent_from + 2_000);
        assert_eq!(
            outputs(program),
            state(false, 1, 0, 0, 0, false, true),
            "silent again for 2 s"
        );
    });
    let _ = std::fs::remove_dir_all(root);
}

/// The README's first try: with the length check taken out, the frame cut short passes. The frame
/// before it, whole, leaves its check byte 63 at the buffer's index 5, and the cut frame delivers
/// only the bytes 0 to 4, so the reader takes the check byte from the frame before: the bytes 30,
/// 20, 10 and 3 add up to 63, which it finds there, and the frame reads as whole (`xwErrors` 0,
/// `xFrameOk` TRUE). Catches a README that names a check which the program does not need, and a
/// buffer that is cleared between frames, which would show the cut frame as one with a wrong check.
#[test]
fn without_its_length_check_a_cut_frame_passes_on_the_byte_the_frame_before_left() {
    let root = example_copy("codesys_frame_reader");
    edit(
        &root,
        "FrameReader.st",
        "IF uxCount + 3 > uxLen THEN",
        "IF FALSE THEN",
    );
    with_program(&root, |program| {
        let mut time = 0;
        for (line, expected) in [
            (1, state(true, 0, 3, 63, 30, true, false)),
            (3, state(true, 0, 3, 63, 30, true, false)),
        ] {
            line_in(program, line);
            let next = time;
            run_to(program, &mut time, next);
            assert_eq!(outputs(program), expected, "line {line}");
        }
    });
    let _ = std::fs::remove_dir_all(root);
}

/// The README's second try: a frame that claims 20 data bytes, with the length check out, puts the
/// check byte at the index 2 + 20 = 22 of the 16-byte buffer, which `abyRx`'s pointer reaches from
/// 0 to 15: the scan ends with `IndexOutOfBounds` for the index 22 and the bounds 0 and 15, where
/// CODESYS reads on into the memory after the buffer (specification 02 §4.2). Catches a pointer
/// that reaches past the array it points into, and a bound taken from the frame's length.
#[test]
fn a_frame_that_claims_more_than_the_buffer_holds_stops_the_scan() {
    let root = example_copy("codesys_frame_reader");
    edit(
        &root,
        "Receive.st",
        "[16#02, 3, 10, 20, 30, 63]",
        "[16#02, 20, 10, 20, 30, 63]",
    );
    edit(
        &root,
        "FrameReader.st",
        "IF uxCount + 3 > uxLen THEN",
        "IF FALSE THEN",
    );
    with_program(&root, |program| {
        line_in(program, 1);
        let error = program
            .scan(Duration::ZERO, &mut NoHooks)
            .expect_err("the check byte lies beyond the buffer");
        assert_eq!(
            error,
            RuntimeError::IndexOutOfBounds {
                index: 22,
                lower: 0,
                upper: 15,
            }
        );
    });
    let _ = std::fs::remove_dir_all(root);
}

/// The variables of `P1` that the README reads with `trust-runtime ctl read`, in its order.
const README_READ: [&str; 9] = [
    "read",
    "P1.iLine",
    "P1.xFramePresent",
    "P1.xwErrors",
    "P1.uxCount",
    "P1.uxChecksum",
    "P1.byLast",
    "P1.xFrameOk",
    "P1.xLineLost",
];

/// The values of one scan, as the README's `read` shows them.
#[derive(Debug, PartialEq)]
struct Shown {
    line: u64,
    present: bool,
    errors: u64,
    count: u64,
    checksum: u64,
    last: u64,
    ok: bool,
    lost: bool,
}

/// The value after the `=` of the line that `read` printed for `P1.<name>`, which has the form
/// `P1.<name> : <type> = <value>`.
fn printed<'a>(text: &'a str, name: &str) -> &'a str {
    let prefix = format!("P1.{name} : ");
    text.lines()
        .find_map(|line| line.trim().strip_prefix(&prefix))
        .and_then(|rest| rest.split_once(" = "))
        .map(|(_, value)| value.trim())
        .unwrap_or_else(|| panic!("P1.{name} in the read:\n{text}"))
}

/// A number as `read` prints it: in decimal, or as `16#` and hexadecimal digits.
fn number(text: &str) -> u64 {
    let digits = text.replace('_', "");
    let parsed = match digits.strip_prefix("16#") {
        Some(hex) => u64::from_str_radix(hex, 16),
        None => digits.parse(),
    };
    parsed.unwrap_or_else(|_| panic!("{text:?} is a number"))
}

/// One `ctl read` of the README's variables: every value is of the same scan.
fn shown(runtime: &Runtime) -> Shown {
    let text = runtime.ctl_ok(&README_READ);
    let value = |name: &str| number(printed(&text, name));
    let flag = |name: &str| match printed(&text, name) {
        "true" => true,
        "false" => false,
        other => panic!("P1.{name} is a Boolean, not {other:?}:\n{text}"),
    };
    Shown {
        line: value("iLine"),
        present: flag("xFramePresent"),
        errors: value("xwErrors"),
        count: value("uxCount"),
        checksum: value("uxChecksum"),
        last: value("byLast"),
        ok: flag("xFrameOk"),
        lost: flag("xLineLost"),
    }
}

/// README steps 6 to 11, as the README types them on the real runtime at 1x: the line starts
/// silent, so there is no frame (`xFramePresent` FALSE, `xwErrors` 1, bit 0) and after the timer's
/// 2 s `xLineLost` is TRUE. Writing `%IW0` makes the line deliver the frame 16#02, 3, 10, 20, 30, 63
/// (`iLine` 1): 3 data bytes, the last 30, and the length byte and the data bytes add up to
/// 3 + 10 + 20 + 30 = 63, the check byte, so `xwErrors` is 0, `xFrameOk` is TRUE and `xLineLost`
/// FALSE; one changed bit (`iLine` 2) makes the second data byte 20 XOR 1 = 21, the bytes add up
/// to 64 and `xwErrors` is 8, bit 3; a frame cut short (`iLine` 3) delivers 5 bytes where 3 + 3 = 6
/// are needed, so `xwErrors` is 4, bit 2, and the reader reads no further (`uxChecksum` and
/// `byLast` stay 0). The outputs `%QX0.0` (`xFrameOk`) and `%QX0.1` (`xLineLost`) follow, and a
/// silent line again is lost again after the timer's 2 s. Catches an input word that does not
/// reach `iLine`, a frame read from other bytes than those the line delivered, a check that
/// misses one of the three faults, an `xLineLost` that never rises or stays up with a frame, and
/// an output on the wrong address.
#[test]
fn the_readmes_ctl_steps_read_each_frame_and_time_out_a_silent_line() {
    let mut runtime = ExampleRuntime::new("codesys_frame_reader").start();
    runtime.wait_for_snapshot(WAIT, "the first scan", |_| true);
    let silent = Shown {
        line: 0,
        present: false,
        errors: 1,
        count: 0,
        checksum: 0,
        last: 0,
        ok: false,
        lost: true,
    };
    runtime.wait_until(WAIT, "the silent line to be lost after 2 s", || {
        shown(&runtime) == silent
    });

    let frame = |line, errors, checksum, last, ok| Shown {
        line,
        present: true,
        errors,
        count: 3,
        checksum,
        last,
        ok,
        lost: false,
    };
    for expected in [
        frame(1, 0, 63, 30, true),
        frame(2, 8, 64, 30, false),
        frame(3, 4, 0, 0, false),
    ] {
        let line = expected.line.to_string();
        runtime.ctl_ok(&["io-write", "%IW0", &line]);
        runtime.wait_until(WAIT, &format!("line {line} to reach a scan"), || {
            shown(&runtime).line == expected.line
        });
        assert_eq!(shown(&runtime), expected, "line {line}");
        let ok = expected.ok;
        runtime.wait_for_snapshot(WAIT, &format!("the outputs of line {line}"), |snapshot| {
            snapshot.text("%QX0.0") == format!("Bool({ok})")
                && snapshot.text("%QX0.1") == "Bool(false)"
        });
    }

    runtime.ctl_ok(&["io-write", "%IW0", "0"]);
    runtime.wait_until(WAIT, "the silent line to be lost again after 2 s", || {
        shown(&runtime) == silent
    });
    runtime.wait_for_snapshot(WAIT, "the outputs of a lost line", |snapshot| {
        snapshot.text("%QX0.0") == "Bool(false)" && snapshot.text("%QX0.1") == "Bool(true)"
    });
    runtime.assert_running_without_fault();
}

/// The README's second try, on the real runtime: with the length check out and a frame that claims
/// 20 data bytes, the check byte lies at the index 2 + 20 = 22 of the 16-byte buffer, which
/// `ADR(pData[uxCount + 2])` reaches from 0 to 15, so the first scan with the frame ends with the
/// runtime error `IndexOutOfBounds`, `array index 22 out of bounds [0..15]`, and the resource is
/// faulted, where CODESYS reads on past the buffer. Catches a pointer that reaches past the buffer
/// it points into, and a fault that does not stop the resource.
#[test]
fn a_frame_that_claims_more_than_the_buffer_holds_faults_the_resource() {
    let runtime = ExampleRuntime::new("codesys_frame_reader")
        .edit_source(
            "src/FrameReader.st",
            "IF uxCount + 3 > uxLen THEN",
            "IF FALSE THEN",
        )
        .edit_source(
            "src/Receive.st",
            "[16#02, 3, 10, 20, 30, 63]",
            "[16#02, 20, 10, 20, 30, 63]",
        )
        .start();
    runtime.wait_for_snapshot(WAIT, "the first scan", |_| true);
    assert_eq!(runtime.status().fault, "none", "{}", runtime.diagnostics());

    runtime.ctl_ok(&["io-write", "%IW0", "1"]);
    runtime.wait_until(WAIT, "the frame to fault the resource", || {
        runtime.status().fault != "none"
    });
    let status = runtime.status();
    assert_eq!(status.state, "faulted", "{}", runtime.diagnostics());
    assert!(
        status
            .fault
            .contains("array index 22 out of bounds [0..15]"),
        "{}\n{}",
        status.fault,
        runtime.diagnostics()
    );
}
