//! An online change of a program with library code (specification 44 NX-29): programs that
//! [`described`] builds on the sample image, whose exchange and lifecycle are stand-ins that note each
//! call. Every expected value is worked out from the specification.

use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use core::cell::{Cell, RefCell};

use trust_plc_abi::kernel::{StandIn, LIBRARY_API};
use trust_plc_abi::library::{form, result, LibCx, NO_INSTANCE};
use trust_plc_abi::FaultCode;

use super::*;
use crate::fault::LibraryPart;
use crate::native::image::{type_kind, EntryRecord, Library, LibraryType};
use crate::native::library_code::exchange::tests::{code_with, point, Memory, Notes};
use crate::native::library_code::{FamilyFault, Unwatched};
use crate::native::memory::ProgramMemory;

/// A family in a test's program. Its state is a shared record of 16 bytes and one of `record` bytes for
/// each instance.
#[derive(Clone, Copy)]
struct Has {
    library: &'static str,
    name: &'static str,
    version: u32,
    converts_from: u32,
    record: u32,
    /// Its instances, each by its path and its kind.
    instances: &'static [(&'static str, &'static str)],
}

/// The family `sockets` of `Comm` with `instances`, of version 2, which converts from version 1.
const fn sockets(instances: &'static [(&'static str, &'static str)]) -> Has {
    Has {
        library: "Comm",
        name: "sockets",
        version: 2,
        converts_from: 1,
        record: 8,
        instances,
    }
}

const fn logs(instances: &'static [(&'static str, &'static str)]) -> Has {
    Has {
        name: "logs",
        ..sockets(instances)
    }
}

/// Where `name` is in `names`, which gets it when it is not there.
fn place(names: &mut Vec<&'static str>, name: &'static str) -> u32 {
    let place = names.iter().position(|&other| other == name);
    let place = place.unwrap_or_else(|| {
        names.push(name);
        names.len() - 1
    });
    u32::try_from(place).unwrap()
}

/// Gives the sample `families` in place of its own. Their blocks, of 8 bytes, lie one after the other in
/// the global `Z`, in place of `Weigher`.
fn described(library: &mut Library, families: &[Has]) {
    let ty = |name, kind, size| LibraryType {
        name,
        kind,
        base: NONE,
        size,
        ..LibraryType::default()
    };
    let (family, instance) = (library.families[0], library.instances[0]);
    let entries = core::mem::take(&mut library.entries);
    library.families.clear();
    library.kinds.clear();
    library.instances.clear();
    let (mut names, mut members) = (Vec::new(), Vec::new());
    let count = |len| u32::try_from(len).unwrap();
    for (index, has) in (0..).zip(families) {
        let (first_kind, first_instance) = (library.kinds.len(), library.instances.len());
        let mut kinds = Vec::new();
        for &(path, kind) in has.instances {
            // The blocks' types come after the sample's own three.
            let (number, type_index) = (place(&mut kinds, kind), 3 + place(&mut names, kind));
            if first_kind + number as usize == library.kinds.len() {
                library.kinds.push(KindRecord {
                    family: index,
                    type_index,
                    reserved: 0,
                });
            }
            let offset = 8 * count(library.instances.len());
            let member = path.strip_prefix("Z.").unwrap();
            members.push((member, type_index, offset, 0));
            library.instances.push(InstanceRecord {
                family: index,
                kind: number,
                path: library.strings.add(path),
                type_index,
                offset,
                ..instance
            });
        }
        library.families.push(FamilyRecord {
            library: library.strings.add(has.library),
            name: library.strings.add(has.name),
            version: has.version,
            converts_from: has.converts_from,
            instance_bytes: has.record,
            queue_bytes: 256,
            first_kind: count(first_kind),
            kinds: count(kinds.len()),
            first_instance: count(first_instance),
            instances: count(has.instances.len()),
            ..family
        });
        let own = entries.iter().cloned();
        library
            .entries
            .extend(own.map(|entry| EntryRecord { index, ..entry }));
    }
    let bytes = 8 * count(members.len());
    let blocks = names
        .iter()
        .map(|&name| ty(name, type_kind::FUNCTION_BLOCK, 8));
    library.types = blocks.collect();
    library.types.push(LibraryType {
        members,
        ..ty("Station", type_kind::STRUCT, bytes)
    });
    let name = library.strings.add("Z");
    library.variables[0].canonical = name;
    library.variables[0].display = name;
    library.variables[0].type_index = 3 + count(names.len());
    library.variables[0].size = bytes;
    library.globals = 64;
}

/// Gives the sample no library code.
fn without_library_code(library: &mut Library) {
    library.tables = false;
    library.entries.clear();
}

std::thread_local! {
    /// The calls of library code, a line each.
    static CALLS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// How the line of a call starts that ends with a division by zero.
    static FAULTS: Cell<&'static str> = const { Cell::new("no call") };
    /// Where the block that a conversion reads lies.
    static PREVIOUS: Cell<(usize, u32)> = const { Cell::new((0, 0)) };
}

fn calls() -> Vec<String> {
    CALLS.with_borrow_mut(core::mem::take)
}

/// Notes a call, `what`, of the changed program or of the running one, and ends it as [`FAULTS`] says.
fn note(new: bool, what: &str) -> u32 {
    let line = format!("{} {what}", if new { "new" } else { "old" });
    let faults = line.starts_with(FAULTS.get());
    CALLS.with_borrow_mut(|calls| calls.push(line));
    if faults {
        FaultCode::DivisionByZero as u32
    } else {
        0
    }
}

/// Which instance of the running program each instance continues, as library code reads it.
fn continued(cx: &mut LibCx) -> Vec<Option<u32>> {
    let instances = cx.instances;
    let read = |number| {
        let mut from = NO_INSTANCE;
        let answer = (LIBRARY_API.continues)(cx, number, &raw mut from);
        assert_eq!(answer == result::NONE, from == NO_INSTANCE);
        (answer == result::DONE).then_some(from)
    };
    (0..instances).map(read).collect()
}

/// The exchange of the changed program or of the running one. Its renumbering call gives a handle to
/// close.
struct Exchange<const NEW: bool>;

impl<const NEW: bool> StandIn for Exchange<NEW> {
    fn call(cx: &mut LibCx) -> u32 {
        let what = match cx.call {
            4 => {
                assert_eq!((cx.now_ns, cx.logical_ns), (150, 0));
                let handle = [5; 4];
                let staged =
                    (LIBRARY_API.stage)(cx, NO_INSTANCE, form::CLOSE_HANDLE, handle.as_ptr(), 4);
                assert_eq!(staged, 0, "there is room for the handle");
                let continued = continued(cx);
                format!("renumbers {}: {continued:?}", cx.family)
            }
            bits => format!("exchanges {} with {bits}", cx.family),
        };
        note(NEW, &what)
    }
}

/// The lifecycle of the changed program or of the running one. The end of an instance stages the
/// removal of its link, and a Stop an event.
struct Life<const NEW: bool>;

impl<const NEW: bool> StandIn for Life<NEW> {
    fn call(cx: &mut LibCx) -> u32 {
        assert_eq!((cx.now_ns, cx.logical_ns), (150, 0));
        let byte = 7;
        let what = match cx.call {
            2 => {
                let staged =
                    (LIBRARY_API.stage)(cx, cx.instance, form::LINK_REMOVAL, &raw const byte, 1);
                assert_eq!(staged, 0, "there is room for the record");
                format!("retires {}.{}", cx.family, cx.instance)
            }
            1 => {
                let staged = (LIBRARY_API.stage)(cx, NO_INSTANCE, form::EVENT, &raw const byte, 1);
                assert_eq!(staged, 0, "there is room for the record");
                format!("stops {}", cx.family)
            }
            _ => {
                PREVIOUS.set((cx.previous.base.addr(), cx.previous.len));
                let (version, continued) = (cx.previous_version, continued(cx));
                format!("converts {} from {version}: {continued:?}", cx.family)
            }
        };
        note(NEW, &what)
    }
}

/// The operation of the changed program or of the running one.
struct Operation<const NEW: bool>;

impl<const NEW: bool> StandIn for Operation<NEW> {
    fn call(cx: &mut LibCx) -> u32 {
        note(NEW, &format!("operates {} for {}", cx.family, cx.call))
    }
}

/// A program with its library code.
struct Program {
    memory: Memory,
    library: LibraryCode,
}

impl Program {
    fn of<const NEW: bool>(change: fn(&mut Library)) -> Self {
        let memory = Memory::new(change);
        let library = code_with::<Exchange<NEW>, Exchange<NEW>, Operation<NEW>, Life<NEW>>(&memory);
        Self { memory, library }
    }

    /// The changed program.
    fn new(change: fn(&mut Library)) -> Self {
        Self::of::<true>(change)
    }

    /// The running program after its first exchange point. The bytes of the first family's shared record
    /// are 16, those of its instances' 17, 18 and so on, and those of the second family's 32 and 33. An
    /// event that an operation of the first family staged waits for the next exchange point.
    fn running(change: fn(&mut Library)) -> Self {
        let mut program = Self::of::<false>(change);
        program.exchange(20);
        for (index, family) in (1..).zip(&mut program.library.families) {
            let family = family.memory.as_mut().unwrap().family();
            let (shared, records) = family.state.split_at_mut(16);
            shared.fill(16 * index);
            let each = records.len() / family.kinds.len();
            for (number, record) in (1..).zip(records.chunks_mut(each)) {
                record.fill(16 * index + number);
            }
        }
        if let Some(family) = program.library.families.first_mut() {
            let mut family = family.memory.as_mut().unwrap().family();
            assert!(family.queue.stage(NO_INSTANCE, form::EVENT, &[1]));
        }
        calls();
        program
    }

    /// An exchange point at the logical time `time`, with what it published.
    fn exchange(&mut self, time: i64) -> Vec<String> {
        let mut notes = Notes::default();
        let exchanged = point(&mut self.library, &mut self.memory, time, &mut notes);
        assert_eq!(exchanged, Ok(()));
        notes.take()
    }

    /// The state of the family `index`: the first byte of each 8.
    fn state(&mut self, index: usize) -> Vec<u8> {
        let memory = self.library.families[index].memory.as_mut();
        let state = memory.unwrap().family().state.iter();
        state.step_by(8).copied().collect()
    }

    /// The staged records: the family, the instance and the form of each.
    fn staged(&mut self) -> Vec<(u32, Option<u32>, u32)> {
        let mut staged = Vec::new();
        for (index, family) in (0..).zip(&mut self.library.families) {
            let family = family.memory.as_mut().unwrap().family();
            staged.extend(family.staged().map(|one| (index, one.instance, one.form)));
        }
        staged
    }

    /// Prepares the change from `running` to this program at 150 on the monotonic clock.
    fn prepare(&mut self, running: &mut Self, watch: &dyn CallWatch) -> Result<(), String> {
        self.library
            .prepare_change(
                &self.memory.image(),
                &mut running.library,
                &running.memory.image(),
                150,
                watch,
            )
            .map_err(|error| error.to_string())
    }
}

/// The refusal of the family `family` for the reason `why`.
fn refusal(family: &str, why: &str) -> Result<(), String> {
    Err(format!(
        "invalid config 'the family '{family}' of the library 'Comm' refuses the change: {why}'"
    ))
}

/// NX-29 and NX-24: an instance goes on in the changed program's instance of the same library, family,
/// kind and path, wherever the two images list them, and takes its record with it, as its family does the
/// shared one. A block that is new, and one whose kind changed, start from zero. Then each family numbers
/// its instances anew. Worked by hand: `Z.S` was instance 2 of the running family 0, whose record holds
/// 19. Catches a connection that the change gives to another block, or to one of another kind, and one
/// that it closes because the family, the kind or the block has another number.
#[test]
fn each_instance_that_goes_on_keeps_its_state() {
    let mut old = Program::running(|library| {
        let blocks = &[
            ("Z.A", "TcpClient"),
            ("Z.B", "TcpClient"),
            ("Z.S", "TcpServer"),
        ];
        described(library, &[sockets(blocks), logs(&[("Z.L", "LogClient")])]);
    });
    let mut new = Program::new(|library| {
        let blocks = &[
            ("Z.S", "TcpServer"),
            ("Z.B", "TcpClient"),
            ("Z.N", "TcpClient"),
            ("Z.A", "TcpServer"),
        ];
        described(library, &[logs(&[("Z.L", "LogClient")]), sockets(blocks)]);
    });

    assert_eq!(new.prepare(&mut old, &Unwatched), Ok(()));

    assert_eq!(new.state(0), [32, 32, 33]);
    assert_eq!(new.state(1), [16, 16, 19, 18, 0, 0]);
    assert_eq!(
        old.state(0),
        [16, 16, 17, 18, 19],
        "the running one's stays"
    );
    let expected = [
        "new renumbers 0: [Some(0)]",
        "new renumbers 1: [Some(2), Some(1), None, None]",
        "old retires 0.0",
    ];
    assert_eq!(calls(), expected);
}

/// NX-24 and NX-29: a block goes on in the same family alone, which its library and its name tell. Here a
/// library `Vendor` has a family `sockets` too, first in the changed program, and Comm's `logs` serves
/// `TcpServer` there, which its `sockets` served before. Catches a block that goes on with the record of
/// a block of another family.
#[test]
fn a_block_goes_on_in_its_own_family_alone() {
    let mut old = Program::running(|library| {
        let blocks = &[("Z.A", "TcpClient"), ("Z.S", "TcpServer")];
        described(library, &[sockets(blocks), logs(&[("Z.L", "LogClient")])]);
    });
    let mut new = Program::new(|library| {
        let vendors = Has {
            library: "Vendor",
            ..sockets(&[("Z.V", "VendorClient")])
        };
        let logs = logs(&[("Z.S", "TcpServer"), ("Z.L", "LogClient")]);
        described(library, &[vendors, logs, sockets(&[("Z.A", "TcpClient")])]);
    });

    assert_eq!(new.prepare(&mut old, &Unwatched), Ok(()));

    let expected = [
        "new renumbers 1: [None, Some(0)]",
        "new renumbers 2: [Some(0)]",
        "old retires 0.1",
    ];
    assert_eq!(calls(), expected);
}

/// NX-29: of several blocks with one path, the first continues the first, and so on; those that find none
/// left start from zero, and those that are left end. Catches two blocks that share one connection.
#[test]
fn blocks_of_one_path_go_on_in_their_order() {
    let two = |library: &mut Library| {
        described(library, &[sockets(&[("Z.T", "TcpClient"); 2])]);
    };
    let three = |library: &mut Library| {
        described(library, &[sockets(&[("Z.T", "TcpClient"); 3])]);
    };

    assert_eq!(
        Program::new(three).prepare(&mut Program::running(two), &Unwatched),
        Ok(())
    );
    assert_eq!(calls(), ["new renumbers 0: [Some(0), Some(1), None]"]);

    let more = Program::new(two).prepare(&mut Program::running(three), &Unwatched);
    assert_eq!(more, Ok(()));
    assert_eq!(
        calls(),
        ["new renumbers 0: [Some(0), Some(1)]", "old retires 0.2"]
    );
}

/// NX-29: first the blocks end whose path the changed program holds with another kind, in the order of
/// its instances and those of one path together, and then the others, in the order of their paths' bytes,
/// whatever their families are.
/// Then the families stop that it does not have. What they leave waits for the swap behind what was
/// staged before. Worked by hand: `Z.L` < `Z.Z` < `Z.a`, since capital letters come before small ones.
/// Catches ends of links in another order than today's runtime reports, a path that goes on under another
/// case, and a family that keeps its connections.
#[test]
fn what_nothing_continues_ends_in_the_order_of_the_paths() {
    let mut old = Program::running(|library| {
        let blocks = &[
            ("Z.Z", "TcpClient"),
            ("Z.a", "TcpClient"),
            ("Z.B", "TcpClient"),
            ("Z.C", "TcpClient"),
            ("Z.C", "TcpClient"),
        ];
        described(library, &[sockets(blocks), logs(&[("Z.L", "LogClient")])]);
    });
    let mut new = Program::new(|library| {
        let blocks = &[
            ("Z.C", "TcpServer"),
            ("Z.B", "TcpServer"),
            ("Z.A", "TcpClient"),
        ];
        described(library, &[sockets(blocks)]);
    });

    assert_eq!(new.prepare(&mut old, &Unwatched), Ok(()));

    let expected = [
        "new renumbers 0: [None, None, None]",
        "old retires 0.3",
        "old retires 0.4",
        "old retires 0.2",
        "old retires 1.0",
        "old retires 0.0",
        "old retires 0.1",
        "old stops 1",
    ];
    assert_eq!(calls(), expected);
    let removal = |family, instance| (family, Some(instance), form::LINK_REMOVAL);
    let expected = [
        (0, None, form::EVENT),
        removal(0, 3),
        removal(0, 4),
        removal(0, 2),
        removal(0, 0),
        removal(0, 1),
        removal(1, 0),
        (1, None, form::EVENT),
    ];
    assert_eq!(old.staged(), expected);
}

/// The one block of the version tests' programs.
const CLIENT: &[(&str, &str)] = &[("Z.A", "TcpClient")];

/// A changed program whose family `sockets` has the version `version`, which converts from
/// `converts_from`, and longer records than the running one's.
macro_rules! versioned {
    ($version:expr, $converts_from:expr) => {
        Program::new(|library| {
            let family = Has {
                version: $version,
                converts_from: $converts_from,
                record: 16,
                ..sockets(CLIENT)
            };
            described(library, &[family]);
        })
    };
}

/// NX-23 and NX-29: state of an older version is converted, never copied: the changed program's code reads
/// the running one's whole block and its version, and writes its own, which is zero until then, before it
/// numbers its instances anew. Catches records of the old layout read as new ones.
#[test]
fn state_of_an_older_version_is_converted() {
    for mut new in [versioned!(3, 1), versioned!(3, 2)] {
        let mut old = Program::running(|library| described(library, &[sockets(CLIENT)]));

        assert_eq!(new.prepare(&mut old, &Unwatched), Ok(()));

        let expected = [
            "new converts 0 from 2: [Some(0)]",
            "new renumbers 0: [Some(0)]",
        ];
        assert_eq!(calls(), expected);
        assert_eq!(new.state(0), [0; 4]);
        let state = old.library.families[0].memory.as_mut().unwrap();
        let state = state.family().state.as_ptr().addr();
        assert_eq!(PREVIOUS.get(), (state, 24));
    }
}

/// NX-23, NX-29 and specification 52 RC-24: a change to code that cannot take the state over is refused
/// with the family and the reason: a version that the code does not convert from, a newer one, and records
/// that changed under one version. Nothing is called. Catches a connection's state that is read with
/// another layout, and one that is dropped without a word.
#[test]
fn state_that_the_changed_code_cannot_take_refuses_the_change() {
    let versions = |from, to| {
        format!("it does not convert its state from the version {from} to the version {to}")
    };
    let layout = "the records of its state have another layout, though their version is still 2";
    let shared = |library: &mut Library| {
        described(library, &[sockets(CLIENT)]);
        library.families[0].shared_bytes = 24;
    };
    let alignment = |library: &mut Library| {
        described(library, &[sockets(CLIENT)]);
        library.families[0].alignment = 4;
    };
    let cases = [
        (versioned!(4, 3), versions(2, 4)),
        (versioned!(3, NONE), versions(2, 3)),
        (versioned!(1, 0), versions(2, 1)),
        (versioned!(2, 1), layout.into()),
        (Program::new(shared), layout.into()),
        (Program::new(alignment), layout.into()),
    ];
    for (mut new, why) in cases {
        let mut old = Program::running(|library| described(library, &[sockets(CLIENT)]));

        let refused = new.prepare(&mut old, &Unwatched);

        assert_eq!(refused, refusal("sockets", &why));
        assert_eq!(calls(), Vec::<String>::new());
    }
}

/// A running program whose change to [`calling`] makes each of the four calls.
fn before() -> Program {
    Program::running(|library| {
        let blocks = &[("Z.A", "TcpClient"), ("Z.B", "TcpClient")];
        described(library, &[sockets(blocks), logs(&[("Z.L", "LogClient")])]);
    })
}

/// A changed program that keeps `Z.B` in a new version of the family, without `Z.A` and the family `logs`.
fn calling() -> Program {
    Program::new(|library| {
        let family = Has {
            version: 3,
            ..sockets(&[("Z.B", "TcpClient")])
        };
        described(library, &[family]);
    })
}

/// NX-29 and NX-32: a fault of any call refuses the change, with the family and the reason, and ends the
/// preparation. The running program then goes on: what it had staged and its state are as before, its next
/// exchange point publishes nothing of the refused change, and the same change can be prepared again.
/// Catches a refused change that reports the links of the running program as gone, one that goes on after
/// its refusal, and one that ends the running program.
#[test]
fn a_fault_of_any_call_refuses_the_change_and_the_running_program_goes_on() {
    let cases = [
        ("new converts", 1, "sockets", "the conversion of its state"),
        ("new renumbers", 2, "sockets", "its renumbering"),
        (
            "old retires 0",
            3,
            "sockets",
            "the end of the instance 'Z.A'",
        ),
        ("old retires 1", 4, "logs", "the end of the instance 'Z.L'"),
        ("old stops", 5, "logs", "its Stop"),
    ];
    for (call, count, family, what) in cases {
        let mut old = before();
        FAULTS.set(call);

        let refused = calling().prepare(&mut old, &Unwatched);

        let why = format!("{what} ended with 'division by zero'");
        assert_eq!(refused, refusal(family, &why));
        assert_eq!(calls().len(), count);
        old.library.change_refused();
        assert_eq!(old.staged(), [(0, None, form::EVENT)]);
        assert_eq!(old.state(0), [16, 16, 17, 18]);

        FAULTS.set("no call");
        assert_eq!(old.exchange(40), ["at 40", "0 None 2 [1]", "done"]);
        assert_eq!(
            calls(),
            ["old exchanges 0 with 0", "old exchanges 1 with 0"]
        );
        assert_eq!(calling().prepare(&mut old, &Unwatched), Ok(()));
        assert_eq!(calls().len(), 5);
    }
}

/// A watch that finds the call late after which it counts to 0.
struct LateAfter(Cell<i32>);

impl CallWatch for LateAfter {
    fn call_starts(&self) {
        self.0.set(self.0.get() - 1);
    }

    fn call_returned(&self) -> bool {
        self.0.get() == 0
    }
}

/// NX-33: each call is one that the watchdog times, and one that returns after its deadline refuses the
/// change. Catches a call that may hang without a word.
#[test]
fn a_call_that_returns_late_refuses_the_change() {
    for late in 1..=5 {
        let refused = calling().prepare(&mut before(), &LateAfter(Cell::new(late)));

        let error = refused.expect_err("a late call");
        assert!(error.ends_with("ended with 'watchdog timeout''"), "{error}");
        assert_eq!(calls().len(), late.unsigned_abs() as usize);
    }
}

/// NX-32 and NX-29: a fault that an operation held refuses the change before any call, and stays the
/// running program's, which its next exchange point raises. Catches a change that hides the fault of the
/// program that it replaces, and a fault that the refusal forgets.
#[test]
fn a_fault_that_an_operation_held_refuses_the_change_and_stays() {
    let mut old = before();
    let held = FamilyFault {
        family: 1,
        part: LibraryPart::Operation,
        fault: LibraryFault {
            instance: None,
            code: FaultCode::DivisionByZero as u32,
            error: RuntimeError::DivisionByZero,
        },
    };
    old.library.held.push(held.clone());

    let refused = calling().prepare(&mut old, &Unwatched);

    assert_eq!(
        refused,
        refusal("logs", "its operation ended with 'division by zero'")
    );
    assert_eq!(calls(), Vec::<String>::new());
    let next = point(&mut old.library, &mut old.memory, 40, &mut Notes::default());
    assert_eq!(next, Err(held));
}

/// NX-28 and NX-29: the swap publishes what the running program's families staged, and at the end of what
/// nothing continues, at the time of the last scan; not as a first exchange, whose end removes the links
/// that nothing staged again. The changed program's operations then run at once, for reason bit 3, and its
/// first exchange has bit 1; the handles to close that its renumbering call gave are no records of a scan.
/// The running program's run is over, so nothing stops it again. Catches ends of links that nobody
/// reports, links that vanish at the swap, a connection that waits for the next scan, and a stop that ends
/// a program that has gone.
#[test]
fn the_swap_publishes_and_the_changed_program_runs_on() {
    let (mut old, mut new) = (before(), calling());
    assert_eq!(new.prepare(&mut old, &Unwatched), Ok(()));
    calls();
    let mut notes = Notes::default();

    let time = Duration::from_nanos(50);
    new.library.take_over(&mut old.library, time, &mut notes);

    let published = [
        "at 50",
        "0 None 2 [1]",
        "0 Some(0) 3 [7]",
        "1 Some(0) 3 [7]",
        "1 None 2 [7]",
        "done",
    ];
    assert_eq!(notes.take(), published);
    let operation = new.library.next_operation(150).expect("an operation");
    new.library.operation_ended(operation.run(150));
    assert_eq!(new.exchange(70), ["at 70, the first", "done"]);
    new.exchange(90);
    let expected = [
        "new operates 0 for 8",
        "new exchanges 0 with 2",
        "new exchanges 0 with 0",
    ];
    assert_eq!(calls(), expected);
    let ended = old
        .library
        .end_run(150, time, false, &Unwatched, &mut Notes::default());
    assert_eq!((ended, calls()), (Ok(()), vec![]));
}

/// NX-29: a program that no exchange point has reached has nothing to end. The one that takes its place
/// begins as at a start: its operations wait for its first exchange, which has the bits 0 and 1. Catches
/// the ends of links that nobody saw, and an operation that opens a connection before its block was
/// called.
#[test]
fn a_change_before_the_first_exchange_begins_as_a_start() {
    let mut old = Program::of::<false>(|library| {
        let blocks = &[("Z.A", "TcpClient"), ("Z.B", "TcpClient")];
        described(library, &[sockets(blocks), logs(&[("Z.L", "LogClient")])]);
    });
    let mut new = calling();

    assert_eq!(new.prepare(&mut old, &Unwatched), Ok(()));
    let time = Duration::from_nanos(50);
    new.library
        .take_over(&mut old.library, time, &mut Notes::default());

    let expected = [
        "new converts 0 from 2: [Some(1)]",
        "new renumbers 0: [Some(1)]",
    ];
    assert_eq!(calls(), expected);
    assert_eq!(new.library.next_operation_ns(), None);
    new.exchange(70);
    assert_eq!(calls(), ["new exchanges 0 with 3"]);
    assert_eq!(new.library.next_operation_ns(), Some(i64::MIN));
}

/// NX-29: a program that has stopped has no run to end either, such as one whose stop failed, which an
/// online change recovers. The changed program begins as at a start, with zeroed state. Catches a
/// connection that the Stop closed and that the changed program takes for open, a second end of what the
/// Stop ended, and operations that never run again.
#[test]
fn a_change_after_the_stop_begins_as_a_start() {
    let (mut old, mut new) = (before(), calling());
    let mut same = Program::new(|library| {
        let blocks = &[("Z.A", "TcpClient"), ("Z.B", "TcpClient")];
        described(library, &[sockets(blocks), logs(&[("Z.L", "LogClient")])]);
    });
    let time = Duration::from_nanos(50);
    let end = |program: &mut Program| {
        let ended = program
            .library
            .end_run(150, time, false, &Unwatched, &mut Notes::default());
        assert_eq!((ended, calls().len()), (Ok(()), 2));
    };
    end(&mut old);

    assert_eq!(same.prepare(&mut old, &Unwatched), Ok(()));
    same.library
        .take_over(&mut old.library, time, &mut Notes::default());

    let renumbers = [
        "new renumbers 0: [Some(0), Some(1)]",
        "new renumbers 1: [Some(0)]",
    ];
    assert_eq!(calls(), renumbers);
    assert_eq!((same.state(0), same.state(1)), (vec![0; 4], vec![0; 3]));
    assert_eq!(same.library.next_operation_ns(), None);
    same.exchange(70);
    assert_eq!(
        calls(),
        ["new exchanges 0 with 3", "new exchanges 1 with 3"]
    );
    assert_eq!(same.library.next_operation_ns(), Some(i64::MIN));

    end(&mut same);
    assert_eq!(new.prepare(&mut same, &Unwatched), Ok(()));
    assert_eq!(calls().len(), 2, "a conversion and a renumbering, no end");
}

/// NX-29: a change to a program without library code ends all of it, and one from such a program begins
/// with zeroed state, which nothing numbers anew. Catches a family that a program without a family table
/// keeps, and code that is called for blocks that did not run.
#[test]
fn a_change_ends_and_begins_the_use_of_library_code() {
    let mut old = before();
    let mut without = Program::new(without_library_code);

    assert_eq!(without.prepare(&mut old, &Unwatched), Ok(()));
    let ends = [
        "old retires 0.0",
        "old retires 0.1",
        "old retires 1.0",
        "old stops 0",
        "old stops 1",
    ];
    assert_eq!(calls(), ends);
    let time = Duration::from_nanos(50);
    without
        .library
        .take_over(&mut old.library, time, &mut Notes::default());
    assert_eq!(without.exchange(70), ["at 70, the first", "done"]);

    let mut new = calling();
    assert_eq!(new.prepare(&mut without, &Unwatched), Ok(()));
    assert_eq!(calls(), Vec::<String>::new());
    assert_eq!(new.state(0), [0; 3]);
}
