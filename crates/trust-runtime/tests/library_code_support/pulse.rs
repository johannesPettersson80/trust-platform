//! The library Pulse, with which the tests run a library's Rust code end to end: it counts the cycles
//! in which a block is active and the calls of its operation, writes a text into the program's buffer,
//! and faults with the number 7 and its count when the program asks for it. Its versions differ in their
//! records.

use std::path::PathBuf;

use super::Library;

/// Its blocks do nothing in Structured Text.
const ST: &str = "NAMESPACE Pulse
FUNCTION_BLOCK Counter
VAR_INPUT
    Active : BOOL;
    Fail : BOOL;
END_VAR
VAR_OUTPUT
    Count : UDINT;
    Worked : UDINT;
    Timed : UDINT;
END_VAR
END_FUNCTION_BLOCK
FUNCTION_BLOCK Writer
VAR_INPUT
    Send : BOOL;
END_VAR
VAR_IN_OUT
    Text : ARRAY[*] OF BYTE;
END_VAR
END_FUNCTION_BLOCK
END_NAMESPACE
";

/// The project whose program is `program` and that selects the library in its version `version`. Version 1
/// counts the cycles in 32 bits, and versions 2 and 3 in 64; version 2 converts from version 1, and
/// version 3 from version 2 alone.
pub fn project(test: &str, version: u32, program: &str) -> PathBuf {
    let library = Library {
        folder: "pulse",
        name: "Pulse",
        st: ST,
        code: &code(version),
    };
    super::project(test, &library, program)
}

/// The library's crate in its version `version`.
fn code(version: u32) -> String {
    let (count, converts, previous) = match version {
        1 => ("u32", "", None),
        2 => ("u64", ", converts_from = 1", Some("u32")),
        3 => ("u64", ", converts_from = 2", Some("u64")),
        other => panic!("Pulse has no version {other}"),
    };
    let convert = previous.map_or_else(String::new, |count| CONVERT.replace("CYCLES", count));
    CODE.replace("VERSION", &version.to_string())
        .replace("CONVERTS", converts)
        .replace("CYCLES", count)
        + &convert
}

/// The conversion of the records of the version before, whose count has the type `CYCLES`.
const CONVERT: &str = r#"
/// The record of the version before.
#[derive(Clone, Copy, State)]
#[repr(C)]
pub struct Before {
    count: CYCLES,
    worked: u32,
    timed: u32,
}

impl Converts for Pulses {
    fn convert<const KINDS: u64>(
        records: &mut RecordsMut<'_, Self>,
        cx: &mut Convert<'_, Self>,
    ) -> Result<(), Fault> {
        let previous = cx.previous::<(), Before>()?;
        for id in cx.instances() {
            let running = cx.continues(id)?;
            if let Some(seen) = running.and_then(|number| previous.record(number)) {
                *records.record_mut(id) = Seen {
                    count: u64::from(seen.count),
                    worked: seen.worked,
                    timed: seen.timed,
                };
            }
        }
        Ok(())
    }
}
"#;

/// The crate without its conversion; `VERSION`, `CONVERTS` and `CYCLES` are what the versions differ in.
const CODE: &str = r#"#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

use trust_plc::family::prelude::*;

trust_plc::families!(Pulses);

/// Counts the cycles and the operations, and writes a text.
#[trust_family(name = "pulses", version = VERSIONCONVERTS)]
#[kinds(Counter = "Pulse.Counter", Writer = "Pulse.Writer")]
#[budget(exchange = "50us", operation = "50us", lifecycle = "50us")]
#[stages(largest = 1)]
pub struct Pulses;

pub struct Counter;

#[members(kind = Counter)]
impl Counter {
    pub const ACTIVE: In<Pulses, bool> = In::new("Active");
    pub const FAIL: In<Pulses, bool> = In::new("Fail");
    pub const COUNT: Out<Pulses, u32> = Out::new("Count");
    pub const WORKED: Out<Pulses, u32> = Out::new("Worked");
    pub const TIMED: Out<Pulses, u32> = Out::new("Timed");
}

pub struct Writer;

#[members(kind = Writer)]
impl Writer {
    pub const SEND: In<Pulses, bool> = In::new("Send");
    pub const TEXT: Buf<Pulses> = Buf::new("Text");
}

/// What the family keeps of each block.
#[derive(Clone, Copy, State)]
#[repr(C)]
pub struct Seen {
    /// The cycles in which it was active.
    count: CYCLES,
    /// The operations that an exchange asked for.
    worked: u32,
    /// The operations whose time had come.
    timed: u32,
}

/// Serves a counter.
fn count(
    records: &mut RecordsMut<'_, Pulses>,
    cx: &mut Exchange<'_, Pulses>,
    id: Id,
) -> Result<(), Fault> {
    let seen = records.record_mut(id);
    if cx.read(id, Counter::FAIL)? {
        let count = u32::try_from(seen.count).unwrap_or(u32::MAX);
        return Err(cx.fault(FaultCode::RustFault, Some(id), [7, i64::from(count), 0]));
    }
    if cx.read(id, Counter::ACTIVE)? {
        seen.count = seen.count.saturating_add(1);
    }
    let count = u32::try_from(seen.count).unwrap_or(u32::MAX);
    cx.write(id, Counter::COUNT, count)?;
    cx.write(id, Counter::WORKED, seen.worked)?;
    cx.write(id, Counter::TIMED, seen.timed)
}

/// Serves a writer.
fn write(cx: &mut Exchange<'_, Pulses>, id: Id) -> Result<(), Fault> {
    if !cx.read(id, Writer::SEND)? {
        return Ok(());
    }
    if let Ok(buffer) = cx.buffer(id, Writer::TEXT)? {
        cx.buffer_write(&buffer, 0, b"pulse")?;
    }
    Ok(())
}

impl Family for Pulses {
    type Shared = ();
    type Instance = Seen;

    fn exchange<const KINDS: u64>(
        records: &mut RecordsMut<'_, Self>,
        cx: &mut Exchange<'_, Self>,
    ) -> Result<(), Fault> {
        for id in cx.instances() {
            if cx.kind(id) == Self::WRITER {
                write(cx, id)?;
            } else {
                count(records, cx, id)?;
            }
        }
        cx.wake();
        Ok(())
    }

    fn renumber<const KINDS: u64>(
        _records: &mut RecordsMut<'_, Self>,
        _cx: &mut Renumber<'_, Self>,
    ) -> Result<(), Fault> {
        Ok(())
    }

    /// Asks to run again after a millisecond.
    fn operation<const KINDS: u64>(
        records: &mut RecordsMut<'_, Self>,
        cx: &mut Operation<'_, Self>,
    ) -> Result<(), Fault> {
        let asked = u32::from(cx.called_for(Reason::Wake));
        let timed = u32::from(cx.called_for(Reason::Time));
        for id in cx.instances() {
            let seen = records.record_mut(id);
            seen.worked = seen.worked.saturating_add(asked);
            seen.timed = seen.timed.saturating_add(timed);
        }
        cx.run_at(cx.now_ns().saturating_add(1_000_000));
        Ok(())
    }

    fn stop<const KINDS: u64>(
        _records: &Records<'_, Self>,
        _cx: &mut Stop<'_, Self>,
    ) -> Result<(), Fault> {
        Ok(())
    }

    fn retire<const KINDS: u64>(
        _records: &Records<'_, Self>,
        _cx: &mut Retire<'_, Self>,
    ) -> Result<(), Fault> {
        Ok(())
    }
}
"#;
