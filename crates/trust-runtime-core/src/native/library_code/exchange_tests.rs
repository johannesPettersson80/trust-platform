//! The exchange point and the publication (specification 44 NX-26 and NX-28), on the sample image of
//! the image tests with two families of `Comm`, each with one block of 8 bytes in the global
//! `Weigher`: `sockets` with `Weigher.Client` at offset 0, and `Comm` with `Weigher.Logger` at 8.
//! Their exchanges are stand-ins at the code offsets 8 and 20, their operations at 12 and 28, and their
//! lifecycles at 24 and 4.
//! Every expected value is worked out from the specification.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use trust_plc_abi::kernel::{Entry, LibEntry, StandIn, LIBRARY_API};
use trust_plc_abi::library::{form, LibCx, NO_INSTANCE};
use trust_plc_abi::{FaultCode, AREA_GLOBALS};

use super::*;
use crate::error::RuntimeError;
use crate::io_address::IoAddress;
use crate::native::image::{
    sample_with_library, type_kind, EntryRecord, FamilyRecord, Image, KindRecord, Library,
    LibraryType, NONE, SYMBOL_OUTPUT,
};
use crate::native::library_code::operation::Idle;
use crate::native::library_code::tests::Change;
use crate::native::library_code::Unwatched;
use crate::native::program::{ModuleCode, Refusal};
use crate::trace::ChangeRef;
use crate::value::Value;

/// `INT` in the sample's types, and the types of these tests after the sample's three.
const INT: u32 = 0;
const CLIENT: u32 = 3;
const LOGGER: u32 = 4;
const STATION: u32 = 5;

pub(in crate::native) fn two_families(library: &mut Library) {
    let ty = |name, kind, members, size| LibraryType {
        name,
        kind,
        base: NONE,
        size,
        members,
        ..LibraryType::default()
    };
    let count = || vec![("Count", INT, 0, u32::from(SYMBOL_OUTPUT))];
    library.types = vec![
        ty("TcpClient", type_kind::FUNCTION_BLOCK, count(), 8),
        ty("LogClient", type_kind::FUNCTION_BLOCK, count(), 8),
        ty(
            "Station",
            type_kind::STRUCT,
            vec![("Client", CLIENT, 0, 0), ("Logger", LOGGER, 8, 0)],
            16,
        ),
    ];
    let mut sockets = library.families[0];
    sockets.instances = 1;
    // Room for the two records of one exchange (NX-28): 8 bytes before each, and 3 bytes and 1 byte
    // each rounded up to 8.
    sockets.queue_bytes = 32;
    let frames = FamilyRecord {
        name: sockets.library,
        first_kind: 1,
        first_instance: 1,
        ..sockets
    };
    library.families = vec![sockets, frames];
    let kind = |family, type_index| KindRecord {
        family,
        type_index,
        reserved: 0,
    };
    library.kinds = vec![kind(0, CLIENT), kind(1, LOGGER)];
    library.instances[1].family = 1;
    library.instances[1].type_index = LOGGER;
    library.variables[0].type_index = STATION;
    library.variables[0].size = 16;
    // The first family's entries lie at 8, 12 and 24 of the sample's 32 bytes of code, and the
    // program's own two at 0 and 16.
    let second = library.entries.clone().into_iter().zip([20, 28, 4]);
    library
        .entries
        .extend(second.map(|(entry, code_offset)| EntryRecord {
            index: 1,
            code_offset,
            ..entry
        }));
}

/// The program between two scans: its image and its global area of 32 bytes.
pub(in crate::native) struct Memory {
    image: Vec<u8>,
    globals: Vec<u8>,
}

impl Memory {
    pub(in crate::native) fn new(change: fn(&mut Library)) -> Self {
        let image = sample_with_library(change, None);
        let read = Image::parse(&image).expect("the image reads");
        assert_eq!(read.check_tables(), Ok(()), "a kernel admits the image");
        Self {
            image,
            globals: vec![0; 32],
        }
    }

    /// The two counts, of `Weigher.Client` and `Weigher.Logger`.
    pub(in crate::native) fn counts(&self) -> (u8, u8) {
        (self.globals[0], self.globals[8])
    }
}

impl ProgramMemory for Memory {
    fn image(&self) -> Image<'_> {
        Image::parse(&self.image).expect("the image reads")
    }

    fn read_area(&self, id: u8, offset: usize, out: &mut [u8]) -> bool {
        id == AREA_GLOBALS
            && self
                .globals
                .get(offset..offset + out.len())
                .is_some_and(|bytes| {
                    out.copy_from_slice(bytes);
                    true
                })
    }

    fn write_area(&mut self, id: u8, offset: usize, data: &[u8]) -> bool {
        id == AREA_GLOBALS
            && self
                .globals
                .get_mut(offset..offset + data.len())
                .is_some_and(|bytes| {
                    bytes.copy_from_slice(data);
                    true
                })
    }

    fn write_image(&mut self, _address: &IoAddress, _value: Value) -> Result<(), RuntimeError> {
        Err(RuntimeError::InvalidExecutionState)
    }
}

/// An exchange that writes 1 more than its call's bits into its block's `Count` and stages two
/// records: the family's event, with the call's bits and the last byte of both times, and then its
/// block's link state.
pub(in crate::native) struct Reports;

fn report(cx: &mut LibCx) -> u32 {
    let count = [cx.call.to_ne_bytes()[0] + 1, 0];
    let event = [
        cx.call.to_ne_bytes()[0],
        cx.now_ns.to_ne_bytes()[0],
        cx.logical_ns.to_ne_bytes()[0],
    ];
    (LIBRARY_API.write)(cx, 0, 0, count.as_ptr(), 2)
        | (LIBRARY_API.stage)(cx, NO_INSTANCE, form::EVENT, event.as_ptr(), 3)
        | (LIBRARY_API.stage)(cx, 0, form::LINK_STATE, event.as_ptr(), 1)
}

impl StandIn for Reports {
    fn call(cx: &mut LibCx) -> u32 {
        report(cx)
    }
}

/// An exchange that does what [`Reports`] does and gives its operation work.
pub(in crate::native) struct Wakes;

impl StandIn for Wakes {
    fn call(cx: &mut LibCx) -> u32 {
        cx.wake = 1;
        report(cx)
    }
}

/// An exchange that does what [`Reports`] does and then ends with a division by zero of its instance.
struct Faults;

impl StandIn for Faults {
    fn call(cx: &mut LibCx) -> u32 {
        let done = report(cx);
        cx.fault.stmt = 0;
        done | FaultCode::DivisionByZero as u32
    }
}

/// The module: each entry of library code with its offset.
struct Code<'a>(&'a [(u32, LibEntry)]);

impl ModuleCode for Code<'_> {
    fn entry(&self, _offset: u32) -> Option<Entry> {
        None
    }

    fn library_entry(&self, offset: u32) -> Option<LibEntry> {
        self.0
            .iter()
            .find(|(at, _)| *at == offset)
            .map(|(_, entry)| *entry)
    }
}

/// The library code of the program of `memory` with the two exchanges, and the operation and the
/// lifecycle of both.
pub(in crate::native) fn code_with<
    First: StandIn,
    Second: StandIn,
    Operation: StandIn,
    Lifecycle: StandIn,
>(
    memory: &Memory,
) -> LibraryCode {
    let operation = LibEntry::standing_in::<Operation>();
    let lifecycle = LibEntry::standing_in::<Lifecycle>();
    let code = [
        (8, LibEntry::standing_in::<First>()),
        (12, operation),
        (24, lifecycle),
        (20, LibEntry::standing_in::<Second>()),
        (28, operation),
        (4, lifecycle),
    ];
    LibraryCode::new(&memory.image(), &Code(&code)).expect("each entry is found")
}

fn code<First: StandIn, Second: StandIn>(memory: &Memory) -> LibraryCode {
    code_with::<First, Second, Idle, Idle>(memory)
}

/// The observer of a cycle that a trace records: what was made visible, a line for each call, and
/// the paths that were changed.
#[derive(Default)]
pub(in crate::native) struct Notes(Vec<String>, Vec<String>);

impl Notes {
    pub(in crate::native) fn take(&mut self) -> Vec<String> {
        core::mem::take(&mut self.0)
    }
}

impl CycleHooks for Notes {
    fn records_changes(&self) -> bool {
        true
    }

    fn on_library_change(&mut self, change: &ChangeRef<'_>) {
        self.1.push(Change::of(change).path);
    }

    fn publication(&mut self) -> Option<&mut dyn Publication> {
        Some(self)
    }
}

impl Publication for Notes {
    fn begin(&mut self, first: bool, time: Duration) {
        let first = if first { ", the first" } else { "" };
        self.0.push(alloc::format!("at {}{first}", time.as_nanos()));
    }

    fn record(&mut self, family: u32, record: Staged<'_>) {
        let Staged {
            instance,
            form,
            record,
        } = record;
        self.0
            .push(alloc::format!("{family} {instance:?} {form} {record:?}"));
    }

    fn end(&mut self) {
        self.0.push("done".into());
    }
}

/// The exchange point of the cycle at the logical time `time`, 100 ns before the clock's.
pub(in crate::native) fn point(
    library: &mut LibraryCode,
    memory: &mut Memory,
    time: i64,
    notes: &mut Notes,
) -> Result<(), FamilyFault> {
    library.exchange_point(memory, time + 100, Duration::from_nanos(time), notes)
}

/// NX-26 and NX-28: an exchange point calls the families in the order of `FAMILIES` with both times,
/// the first one with bit 0 and the next without it, and then publishes their records in the same
/// order at the cycle's logical time, each once. The program's changes come in the order of the
/// calls. Catches families or records in another order, a publication without the logical time, a
/// second cycle that still counts as the first, and records published twice.
#[test]
fn an_exchange_point_exchanges_with_every_family_and_then_publishes() {
    let mut memory = Memory::new(two_families);
    let mut library = code::<Reports, Reports>(&memory);
    let mut notes = Notes::default();

    let result = point(&mut library, &mut memory, 20, &mut notes);

    assert_eq!(result, Ok(()));
    assert_eq!(
        notes.take(),
        [
            "at 20, the first",
            "0 None 2 [1, 120, 20]",
            "0 Some(0) 1 [1]",
            "1 None 2 [1, 120, 20]",
            "1 Some(0) 1 [1]",
            "done",
        ]
    );
    assert_eq!(memory.counts(), (2, 2));
    assert_eq!(notes.1, ["Weigher.Client.Count", "Weigher.Logger.Count"]);

    let result = point(&mut library, &mut memory, 40, &mut notes);

    assert_eq!(result, Ok(()));
    assert_eq!(
        notes.take(),
        [
            "at 40",
            "0 None 2 [0, 140, 40]",
            "0 Some(0) 1 [0]",
            "1 None 2 [0, 140, 40]",
            "1 Some(0) 1 [0]",
            "done",
        ]
    );
}

/// NX-26, NX-28 and NX-32: a fault of an exchange ends the exchange point at once and names its
/// family, its part and its instance. The families after it do not exchange and nothing is
/// published. What the exchanges wrote stays, and what they staged waits for the drain at the end of
/// the run, which publishes it once, at its own time. Catches a later family that still runs, records
/// that a faulted point publishes or loses, and stores that it takes back.
#[test]
fn a_fault_of_an_exchange_ends_the_point_and_what_was_staged_waits_for_the_drain() {
    let fault = |family| FamilyFault {
        family,
        part: LibraryPart::Exchange,
        fault: LibraryFault {
            instance: Some(0),
            code: FaultCode::DivisionByZero as u32,
            error: RuntimeError::DivisionByZero,
        },
    };
    let mut memory = Memory::new(two_families);
    let mut library = code::<Reports, Faults>(&memory);
    let mut notes = Notes::default();

    let result = point(&mut library, &mut memory, 20, &mut notes);

    assert_eq!(result, Err(fault(1)));
    assert!(notes.take().is_empty(), "nothing is published");
    assert_eq!(memory.counts(), (2, 2));
    let mut end = |library: &mut LibraryCode| {
        let time = Duration::from_nanos(30);
        library.end_run(130, time, true, &Unwatched, &mut notes)
    };
    assert_eq!(end(&mut library), Ok(()));
    assert_eq!(
        notes.take(),
        [
            "at 30",
            "0 None 2 [1, 120, 20]",
            "0 Some(0) 1 [1]",
            "1 None 2 [1, 120, 20]",
            "1 Some(0) 1 [1]",
            "done",
        ]
    );
    let mut memory = Memory::new(two_families);
    let mut library = code::<Faults, Reports>(&memory);
    let result = point(&mut library, &mut memory, 20, &mut notes);
    assert_eq!(result, Err(fault(0)));
    assert_eq!(
        memory.counts(),
        (2, 0),
        "the second family did not exchange"
    );
}

/// NX-28: the first exchange point of a program without library code publishes too, so that the
/// links of the program before it go; its later ones have nothing to publish. Catches the links of
/// another program that outlive it.
#[test]
fn the_first_exchange_point_of_a_program_without_library_code_lets_the_older_links_go() {
    let mut memory = Memory::new(|library| {
        library.tables = false;
        library.entries.clear();
    });
    let mut library = code::<Reports, Reports>(&memory);
    let mut notes = Notes::default();

    for time in [20, 40] {
        assert_eq!(point(&mut library, &mut memory, time, &mut notes), Ok(()));
    }

    assert_eq!(notes.take(), ["at 20, the first", "done"]);
    assert!(notes.1.is_empty(), "no library code, no change");
}

/// Specification 44 §10.2, step 6: a kernel refuses a program with an entry that its platform cannot
/// reach, and names it: the first family's exchange at 8, its operation at 12 and its lifecycle at 24.
/// Catches a family of which a part is left out without a word.
#[test]
fn an_entry_that_the_platform_cannot_reach_refuses_the_program() {
    let memory = Memory::new(two_families);
    let refused = |code: &[(u32, LibEntry)]| LibraryCode::new(&memory.image(), &Code(code)).err();

    assert_eq!(refused(&[]), Some(Refusal::Entry(8)));
    let [exchange, operation] = [8, 12].map(|at| (at, LibEntry::standing_in::<Idle>()));
    assert_eq!(refused(&[exchange]), Some(Refusal::Entry(12)));
    assert_eq!(refused(&[exchange, operation]), Some(Refusal::Entry(24)));
}
