//! The library area and the kernel's functions for library code (specification 44 NX-23, NX-25,
//! NX-26 and NX-28), on the sample image of the image tests with one family of two kinds: `UdpSocket`
//! (0) and `TcpClient` (1), whose two instances lie in the global `Weigher` at the start of the global
//! area of 128 bytes:
//!
//! - `Weigher.Client`, a `TcpClient` of 44 bytes at offset 0: `Enable` (input, `BOOL`, at 0),
//!   `Connected` (output, `BOOL`, at 1), `Received` (output, `UDINT`, at 4), `RxBuffer` (in-out
//!   `ARRAY[*] OF BYTE`, at 8), `Count` (`INT`, at 40) and `Limit` (constant, `INT`, at 42), whose
//!   numbers are 0 to 5;
//! - `Weigher.Logger`, a `LogClient` of 72 bytes at offset 44, which extends `TcpClient` by
//!   `SockResult` (output, `UDINT`, at 44), an `Enable` of its own (`BOOL`, at 48), the hidden
//!   `__CLASS` (`INT`, at 50) and `Other` (in-out `INT`, at 52), whose numbers are 6 to 9, and by the
//!   property `Total`, an alias of `Received`;
//! - `Weigher.Bytes`, an `ARRAY[0..7] OF BYTE` at offset 116, to 124.
//!
//! Every expected value is worked out from the specification.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use trust_plc_abi::kernel::LibrarySink;
use trust_plc_abi::library::{exchange, form, lifecycle, part, result, Buffer, LibCx, NO_INSTANCE};
use trust_plc_abi::module::GENERATION;
use trust_plc_abi::{FaultCode, FaultRecord, RefValue, AREA_CALL, AREA_GLOBALS, AREA_INPUTS};

use super::calls::Calls;
use super::*;
use crate::fault::Misuse;
use crate::io_address::IoAddress;
use crate::native::image::{
    sample_with_library, type_kind, Image, KindRecord, Library, LibraryType, SymbolRecord,
    MEMBER_ALIAS, NONE, SYMBOL_CONSTANT, SYMBOL_INPUT, SYMBOL_IN_OUT, SYMBOL_OUTPUT,
};
use crate::trace::ChangeRef;
use crate::value::Value;

/// `INT` and `UDINT` in the sample's types, and the types of these tests after them.
pub(super) const INT: u32 = 0;
const UDINT: u32 = 2;
pub(super) const TCP_CLIENT: u32 = 3;
const LOG_CLIENT: u32 = 4;
const STATION: u32 = 6;
const BYTE: u32 = 7;
pub(super) const OPEN_BYTES: u32 = 8;
const ANY_BYTES: u32 = 9;
const BYTES: u32 = 10;
const BOOL: u32 = 11;
const TO_INT: u32 = 12;
const UDP_SOCKET: u32 = 13;

/// The offset of `Weigher.Logger`, and of `Weigher.Bytes`.
const LOGGER: usize = 44;
const ARRAY: usize = 116;

pub(super) fn blocks(library: &mut Library) {
    let [input, output, in_out, constant] =
        [SYMBOL_INPUT, SYMBOL_OUTPUT, SYMBOL_IN_OUT, SYMBOL_CONSTANT].map(u32::from);
    let client = vec![
        ("Enable", BOOL, 0, input),
        ("Connected", BOOL, 1, output),
        ("Received", UDINT, 4, output),
        ("RxBuffer", ANY_BYTES, 8, in_out),
        ("Count", INT, 40, 0),
        ("Limit", INT, 42, constant),
    ];
    let mut logger = client.clone();
    logger.extend([
        ("SockResult", UDINT, 44, output),
        ("Enable", BOOL, 48, 0),
        ("__CLASS", INT, 50, 0),
        ("Other", TO_INT, 52, in_out),
        ("Total", UDINT, 4, output | MEMBER_ALIAS),
    ]);
    let ty = |name, kind, base, size| LibraryType {
        name,
        kind,
        base,
        size,
        ..LibraryType::default()
    };
    library.types = vec![
        LibraryType {
            members: client,
            ..ty("TcpClient", type_kind::FUNCTION_BLOCK, NONE, 44)
        },
        LibraryType {
            members: logger,
            ..ty("LogClient", type_kind::FUNCTION_BLOCK, TCP_CLIENT, 72)
        },
        ty("TcpAlias", type_kind::ALIAS, TCP_CLIENT, 44),
        LibraryType {
            members: vec![
                ("Client", TCP_CLIENT, 0, 0),
                ("Logger", LOG_CLIENT, 44, 0),
                ("Bytes", BYTES, 116, 0),
            ],
            ..ty("Station", type_kind::STRUCT, NONE, 124)
        },
        ty("BYTE", type_kind::BYTE, 0, 1),
        LibraryType {
            bounds: vec![(0, i64::MAX)],
            ..ty("", type_kind::ARRAY, BYTE, 0)
        },
        ty("", type_kind::REFERENCE, OPEN_BYTES, 32),
        LibraryType {
            bounds: vec![(0, 7)],
            ..ty("", type_kind::ARRAY, BYTE, 8)
        },
        ty("BOOL", type_kind::BOOL, 0, 1),
        ty("", type_kind::REFERENCE, INT, 16),
        ty("UdpSocket", type_kind::FUNCTION_BLOCK, NONE, 4),
    ];
    let kind = |type_index| KindRecord {
        family: 0,
        type_index,
        reserved: 0,
    };
    library.kinds = vec![kind(UDP_SOCKET), kind(TCP_CLIENT)];
    library.families[0].kinds = 2;
    library.families[0].queue_bytes = 64;
    library.instances[0].kind = 1;
    library.instances[1].kind = 1;
    library.instances[1].offset = 44;
    library.variables[0].type_index = STATION;
    library.variables[0].size = 124;
    library.globals = 128;
}

/// The program between two scans: its image and its global area.
pub(super) struct Memory {
    pub(super) image: Vec<u8>,
    pub(super) globals: Vec<u8>,
    /// The bytes that were written out to the addresses bound there: area, offset and length.
    held: Vec<(u8, u32, u32)>,
    /// Whether the address of `Weigher.Logger.Received` refuses what was written, as one of whole
    /// milliseconds refuses some `TIME`s: the member then takes the address's own value, 7.
    refuses: bool,
}

impl Memory {
    pub(super) fn new() -> Self {
        let image = sample_with_library(blocks, None);
        let read = Image::parse(&image).expect("the image reads");
        assert_eq!(read.check_tables(), Ok(()), "a kernel admits the image");
        Self {
            image,
            globals: vec![0; 128],
            held: Vec::new(),
            refuses: false,
        }
    }

    /// The program with the reference `reference` in the `RxBuffer` of `Weigher.Logger`.
    pub(super) fn with_buffer(reference: RefValue) -> Self {
        let mut memory = Self::new();
        memory.globals[LOGGER + 8..LOGGER + 24].copy_from_slice(&reference.to_bytes());
        memory
    }

    fn place(&self, id: u8, offset: usize, len: usize) -> Option<core::ops::Range<usize>> {
        let place = offset..offset.checked_add(len)?;
        (id == AREA_GLOBALS && place.end <= self.globals.len()).then_some(place)
    }
}

impl ProgramMemory for Memory {
    fn image(&self) -> Image<'_> {
        Image::parse(&self.image).expect("the image reads")
    }

    fn read_area(&self, id: u8, offset: usize, out: &mut [u8]) -> bool {
        let Some(place) = self.place(id, offset, out.len()) else {
            return false;
        };
        out.copy_from_slice(&self.globals[place]);
        true
    }

    fn write_area(&mut self, id: u8, offset: usize, data: &[u8]) -> bool {
        let Some(place) = self.place(id, offset, data.len()) else {
            return false;
        };
        self.globals[place].copy_from_slice(data);
        true
    }

    fn write_image(&mut self, _address: &IoAddress, _value: Value) -> Result<(), RuntimeError> {
        Err(RuntimeError::InvalidExecutionState)
    }

    fn hold_bound_bytes(&mut self, area: u8, offset: u32, length: u32) -> Result<(), RuntimeError> {
        self.held.push((area, offset, length));
        if self.refuses {
            self.globals[LOGGER + 4..LOGGER + 8].copy_from_slice(&[7, 0, 0, 0]);
            return Err(RuntimeError::InvalidExecutionState);
        }
        Ok(())
    }
}

pub(super) fn invocation(part: u32, call: u32) -> Invocation {
    Invocation {
        part,
        call,
        instance: None,
        now_ns: 0,
        logical_ns: 0,
    }
}

/// A change that a cycle's observer got: the variable's path and its type's name, the offset of a
/// part of it, and the bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Change {
    pub(super) path: String,
    type_name: String,
    offset: Option<u32>,
    bytes: Vec<u8>,
}

impl Change {
    pub(super) fn of(change: &ChangeRef<'_>) -> Self {
        let (path, type_name, offset, bytes) = match *change {
            ChangeRef::VariableWrite {
                path,
                type_name,
                value,
            } => (path, type_name, None, value),
            ChangeRef::PartWrite {
                path,
                type_name,
                offset,
                bytes,
            } => (path, type_name, Some(offset), bytes),
            ref other => panic!("no change of library code: {other:?}"),
        };
        Self {
            path: path.into(),
            type_name: type_name.into(),
            offset,
            bytes: bytes.to_vec(),
        }
    }
}

/// The observer of a cycle that a trace records.
#[derive(Default)]
pub(super) struct Recording(Vec<Change>);

impl CycleHooks for Recording {
    fn records_changes(&self) -> bool {
        true
    }

    fn on_library_change(&mut self, change: &ChangeRef<'_>) {
        self.0.push(Change::of(change));
    }
}

/// What a part's calls did: their answer, the first misuse and the changes recorded.
pub(super) type Done<T> = (T, Option<LibraryFault>, Vec<Change>);

/// What `calls` do as the part `part`, called for `call`, with the family's memory `area`.
pub(super) fn as_part<T>(
    memory: &mut Memory,
    area: &mut FamilyMemory,
    (part, call): (u32, u32),
    calls: impl FnOnce(&mut dyn LibrarySink) -> T,
) -> Done<T> {
    let family = area.family();
    let mut names = Names::new(&memory.image()).expect("the names");
    let room = |names: &Names| (names.path.capacity(), names.type_name.capacity());
    let reserved = room(&names);
    let mut recording = Recording::default();
    let program = Program {
        memory,
        names: &mut names,
        hooks: &mut recording,
    };
    let program = (part == part::EXCHANGE && call & exchange::RENUMBER == 0).then_some(program);
    let mut sink = Calls::new(
        invocation(part, call),
        family.record,
        program,
        family.queue,
        family.continues,
    );
    let answer = calls(&mut sink);
    let misuse = sink.misuse;
    assert_eq!(room(&names), reserved, "a scan makes no room for a name");
    (answer, misuse, recording.0)
}

/// What `calls` do as an exchange of a family with new memory.
pub(super) fn exchange<T>(
    memory: &mut Memory,
    calls: impl FnOnce(&mut dyn LibrarySink) -> T,
) -> Done<T> {
    let mut area = FamilyMemory::new(&memory.image(), 0).expect("the family's memory");
    as_part(memory, &mut area, (part::EXCHANGE, 0), calls)
}

/// The misuse of the function at place `function` by its argument `argument`, of `instance`.
pub(super) fn misuse(
    function: u32,
    argument: u32,
    value: i64,
    instance: Option<u32>,
) -> Option<LibraryFault> {
    let error = RuntimeError::LibraryMisuse(Misuse {
        function,
        argument,
        value,
    });
    Some(LibraryFault {
        instance,
        code: FaultCode::ModuleInternal as u32,
        error,
    })
}

/// The checked buffer of the logger, whose reference names the 8 bytes of `Weigher.Bytes`.
pub(super) const CHECKED: Buffer = Buffer {
    instance: 1,
    member: 3,
    len: 8,
};

/// A reference to the `extent` bytes at `offset` of the global area.
pub(super) fn global(offset: u32, extent: u32) -> RefValue {
    RefValue {
        area: AREA_GLOBALS,
        kind: RefValue::VARIABLE,
        generation: GENERATION,
        offset,
        extent,
        position: 0,
    }
}

/// NX-23, NX-24: before its first call a family's state is all zero, its queue is empty, each
/// instance has its kind and continues none; and so it is again after a restart (NX-29). Catches
/// records that start with what memory held or with the last run's, and kinds left 0 or taken away
/// (both instances are of kind 1).
#[test]
fn a_familys_new_memory_holds_the_kinds_and_nothing_else() {
    let memory = Memory::new();
    let mut area = FamilyMemory::new(&memory.image(), 0).unwrap();
    for restarted in [false, true] {
        if restarted {
            let mut family = area.family();
            family.state.fill(7);
            family.continues.fill([0; 4]);
            assert!(family.queue.stage(0, form::EVENT, &[7]));
            area.start_again();
        }
        let family = area.family();
        // The shared record of 16 bytes and two records of 8 (the sample's family).
        assert_eq!(family.state, [0; 32]);
        assert_eq!(family.kinds, [1u32.to_ne_bytes(); 2]);
        assert_eq!(family.continues, [NO_INSTANCE.to_ne_bytes(); 2]);
        assert_eq!(family.staged().count(), 0);
    }
    assert_eq!(
        FamilyMemory::new(&memory.image(), 1).err(),
        Some(RuntimeError::InvalidBundle(
            "the program image's family table does not read".into()
        ))
    );
}

/// NX-23: a family's memory begins at a multiple of 8 wherever the allocator put it, which on a chip can
/// be any multiple of 4. Catches records whose 64-bit fields lie where the CPU does not read them.
#[test]
fn a_familys_memory_begins_at_a_multiple_of_8() {
    let block = [0; 24];
    for put in 0..8 {
        let bytes = &block[put..];
        let start = area::first_aligned(bytes);
        assert!(start < 8, "no more than the 7 bytes there are for it");
        assert_eq!(bytes[start..].as_ptr() as usize % 8, 0, "{put} bytes on");
    }
}

/// NX-25's context: an exchange receives its family, part and reason, both times, the family's
/// number of instances with their kinds, and the family's state block. Retire receives its instance.
/// Catches a field left at its start or given another's value.
#[test]
fn a_part_receives_its_context() {
    let memory = Memory::new();
    let mut area = FamilyMemory::new(&memory.image(), 0).unwrap();
    let mut family = area.family();
    let (state, kinds) = (family.state.as_mut_ptr(), family.kinds.as_ptr());
    let cx = family.context(&Invocation {
        part: part::EXCHANGE,
        call: exchange::FIRST_SINCE_CHANGE,
        instance: None,
        now_ns: 5_000,
        logical_ns: 20_000_000,
    });
    assert_eq!((cx.family, cx.part, cx.call), (0, 1, 2));
    assert_eq!((cx.instance, cx.instances), (0xFFFF_FFFF, 2));
    assert_eq!((cx.now_ns, cx.logical_ns), (5_000, 20_000_000));
    assert_eq!((cx.state.base, cx.state.len), (state, 32));
    assert_eq!(cx.kinds, kinds.cast());
    let retired = family.context(&Invocation {
        instance: Some(1),
        ..invocation(part::LIFECYCLE, lifecycle::RETIRE)
    });
    assert_eq!((retired.part, retired.call, retired.instance), (3, 2, 1));
}

/// NX-25: what an entry wrote for the kernel, and NX-32: its fault, with the instance in `stmt`.
/// `deadline_ns` at `i64::MAX` is no deadline, and a number of `more` or `wake` that is not 0 is a
/// yes. Catches a deadline of 292 years, an instance that the family does not have (2 of 2, and
/// `0xFFFF_FFFF`, none) and a fault that loses its detail.
#[test]
fn a_part_gives_back_what_it_wrote_or_its_fault() {
    let mut cx = LibCx::new(0, part::OPERATION, 0);
    let mut expected = Returned {
        deadline_ns: None,
        more: false,
        wake: false,
    };
    assert_eq!(returned(&cx, 0, 2), Ok(expected));
    (cx.deadline_ns, cx.more, cx.wake) = (7, 2, 1);
    (expected.deadline_ns, expected.more, expected.wake) = (Some(7), true, true);
    assert_eq!(returned(&cx, 0, 2), Ok(expected));

    let code = FaultCode::IndexOutOfBounds as u32;
    for (stmt, instance) in [(1, Some(1)), (2, None), (NO_INSTANCE, None)] {
        cx.fault = FaultRecord {
            code,
            stmt,
            detail: [9, 0, 7],
        };
        let error = RuntimeError::IndexOutOfBounds {
            index: 9,
            lower: 0,
            upper: 7,
        };
        assert_eq!(
            returned(&cx, code, 2),
            Err(LibraryFault {
                instance,
                code,
                error
            })
        );
    }
}

/// NX-25: `member` finds a member of the instance's own type by its name, without case, and writes
/// its place in the type's list from 0, inherited members included; of two of one name the first,
/// the base's `Enable` (0) and not the logger's own (7). A hidden name, a property and a name that
/// the type does not have are none, 2, and nothing is written: `SockResult` is the logger's alone.
#[test]
fn a_member_is_found_by_its_name() {
    let mut memory = Memory::new();
    let mut find = |instance, name: &str| {
        let mut number = 99;
        let (answer, misused, _) = exchange(&mut memory, |api| {
            api.member(instance, Some(name.as_bytes()), Some(&mut number))
        });
        assert_eq!(misused, None, "{name}");
        (answer, number)
    };
    assert_eq!(find(0, "Received"), (0, 2));
    assert_eq!(find(0, "rxBUFFER"), (0, 3));
    assert_eq!(find(1, "Received"), (0, 2));
    assert_eq!(find(1, "SockResult"), (0, 6));
    assert_eq!(find(1, "Enable"), (0, 0));
    for (instance, name) in [
        (0, "SockResult"),
        (1, "__CLASS"),
        (1, "Total"),
        (1, "Receive"),
        (1, ""),
    ] {
        assert_eq!(find(instance, name), (2, 99), "{name}");
    }
}

/// NX-25, NX-26: a member's bytes are read and written where the instance holds it, and no byte
/// beside them. `Received` of the logger is the 4 bytes at 44 + 4 = 48. While a trace records, a
/// write that changes the bytes is a change of kind 1 with the member's path, its type's name and its
/// bytes; one that leaves them is none.
#[test]
fn a_members_bytes_are_read_and_written_where_it_lies() {
    let mut memory = Memory::new();
    memory.globals.fill(0xAA);
    memory.globals[48..52].copy_from_slice(&[1, 2, 3, 4]);
    let mut read = [0; 4];
    let (answers, misused, changes) = exchange(&mut memory, |api| {
        [
            api.read(1, 2, Some(&mut read)),
            api.write(1, 2, Some(&[5, 6, 7, 8])),
            api.write(1, 4, Some(&[0xAA, 0xAA])),
            api.write(1, 4, Some(&[9, 0])),
        ]
    });
    assert_eq!((answers, misused), ([0; 4], None));
    assert_eq!(read, [1, 2, 3, 4]);
    let mut expected = vec![0xAA; 128];
    expected[48..52].copy_from_slice(&[5, 6, 7, 8]);
    expected[84..86].copy_from_slice(&[9, 0]);
    assert_eq!(memory.globals, expected);
    let change = |path: &str, type_name: &str, bytes: &[u8]| Change {
        path: path.into(),
        type_name: type_name.into(),
        offset: None,
        bytes: bytes.to_vec(),
    };
    assert_eq!(
        changes,
        [
            // The sample's `UDINT` has no name.
            change("Weigher.Logger.Received", "", &[5, 6, 7, 8]),
            change("Weigher.Logger.Count", "INT", &[9, 0]),
        ]
    );
}

/// NX-26 with §5.6 and §13.3: what is written goes out to the address that it is bound to: the 4
/// bytes of the logger's `Received` at 48, and 3 bytes of `Weigher.Bytes` at 121. A `TIME` that the
/// address cannot hold leaves the member with the address's value; the library did nothing wrong,
/// and a trace shows no value that the member never had. Catches an output bound to an address that
/// the next sample puts back, and a program stopped for a time that only its address refuses.
#[test]
fn a_write_reaches_the_address_that_it_is_bound_to() {
    let mut memory = Memory::with_buffer(global(116, 8));
    let (answers, misused, _) = exchange(&mut memory, |api| {
        [
            api.write(1, 2, Some(&[1, 2, 3, 4])),
            api.buffer_write(Some(CHECKED), 5, Some(&[1, 2, 3])),
        ]
    });
    assert_eq!((answers, misused), ([0; 2], None));
    assert_eq!(memory.held, [(AREA_GLOBALS, 48, 4), (AREA_GLOBALS, 121, 3)]);

    memory.refuses = true;
    let (answer, misused, changes) =
        exchange(&mut memory, |api| api.write(1, 2, Some(&[9, 9, 9, 9])));
    assert_eq!((answer, misused, changes), (0, None, vec![]));
    assert_eq!(memory.globals[48..52], [7, 0, 0, 0]);
}

/// NX-26: `buffer` checks the reference of an in-out member in the order 8 `NULL`, 9 no variable, 11
/// an area whose variables keep nothing between the scans, 10 another generation, 12 an extent
/// outside the area (which ends at 128). A buffer in a call's own variable is 11 and not 10, although
/// its number stands where a generation would. One that passes gives its instance, member and length;
/// one that fails writes nothing.
#[test]
fn a_buffers_reference_is_checked_as_a_dereference_is() {
    let good = global(116, 8);
    let other = GENERATION + 1;
    let of_kind = |kind| RefValue { kind, ..good };
    let of_area = |area, generation| RefValue {
        area,
        generation,
        ..good
    };
    for (reference, expected) in [
        (good, 0),
        (global(120, 8), 0),
        (global(121, 8), 12),
        (global(u32::MAX, 8), 12),
        (RefValue::NULL_REF, 8),
        (of_kind(RefValue::INSTANCE), 9),
        (of_area(AREA_INPUTS, GENERATION), 11),
        (of_area(AREA_CALL, other), 11),
        (of_area(AREA_GLOBALS, other), 10),
    ] {
        let mut memory = Memory::with_buffer(reference);
        let mut buffer = Buffer::default();
        let (answer, misused, _) = exchange(&mut memory, |api| api.buffer(1, 3, Some(&mut buffer)));
        assert_eq!((answer, misused), (expected, None), "{reference:?}");
        let checked = Buffer {
            instance: 1,
            member: 3,
            len: 8,
        };
        let written = if expected == 0 {
            checked
        } else {
            Buffer::default()
        };
        assert_eq!(buffer, written, "{reference:?}");
    }
}

/// NX-25, NX-26: bytes of a buffer are read and written from the offset, up to its end. The
/// logger's buffer names `Weigher.Bytes`, 8 bytes at 116: three bytes from offset 5 are those at 121
/// to 123. Each write of at least one byte is a change of kind 8 with the variable's path and type,
/// the offset and the bytes, also when it leaves them as they were; one of none is no change.
#[test]
fn a_buffers_bytes_are_read_and_written_from_an_offset() {
    let mut memory = Memory::with_buffer(global(116, 8));
    let mut read = [9; 4];
    let (answers, misused, changes) = exchange(&mut memory, |api| {
        let mut buffer = Buffer::default();
        assert_eq!(api.buffer(1, 3, Some(&mut buffer)), 0);
        [
            api.buffer_write(Some(buffer), 5, Some(&[1, 2, 3])),
            api.buffer_write(Some(buffer), 5, Some(&[1])),
            api.buffer_write(Some(buffer), 8, Some(&[])),
            api.buffer_read(Some(buffer), 4, Some(&mut read)),
            api.buffer_read(Some(buffer), 8, Some(&mut [])),
        ]
    });
    assert_eq!((answers, misused), ([0; 5], None));
    assert_eq!(read, [0, 1, 2, 3]);
    assert_eq!(
        memory.globals[ARRAY..],
        [0, 0, 0, 0, 0, 1, 2, 3, 0, 0, 0, 0]
    );
    let change = |bytes: &[u8]| Change {
        path: "Weigher.Bytes".into(),
        type_name: "ARRAY[0..7] OF BYTE".into(),
        offset: Some(5),
        bytes: bytes.to_vec(),
    };
    assert_eq!(changes, [change(&[1, 2, 3]), change(&[1])]);
}

/// Specification 34 MEM-09: the room for the names of a change is made when the program is
/// installed, for its longest path and type name. Here `Weigher`'s last member is
/// `Telegrams2 : ARRAY[-10..-9] OF ARRAY[9..12] OF BYTE`: `Weigher.Telegrams2[-10][12]` takes 8 + 10 +
/// 5 + 4 = 27 bytes, two more than `Weigher.Logger.SockResult`. The longest type name is its own,
/// 18 + 20 = 38 bytes, one more than `ARRAY[0..9223372036854775807] OF BYTE`. A buffer that is one of
/// the inner arrays has that array's path. Catches a room measured by one bound alone, whose index
/// is the shorter one, and a write into an inner array recorded as one into the whole variable.
#[test]
fn the_names_of_a_change_have_their_room_before_the_program_runs() {
    let rows = |library: &mut Library| {
        blocks(library);
        let array = |lower, upper, element, size| LibraryType {
            name: "",
            kind: type_kind::ARRAY,
            base: element,
            size,
            bounds: vec![(lower, upper)],
            ..LibraryType::default()
        };
        library.types.push(array(9, 12, BYTE, 4));
        library.types.push(array(-10, -9, UDP_SOCKET + 1, 8));
        library.types[(STATION - TCP_CLIENT) as usize].members[2] =
            ("Telegrams2", UDP_SOCKET + 2, 116, 0);
    };
    let mut memory = Memory::with_buffer(global(120, 4));
    memory.image = sample_with_library(rows, None);
    let names = Names::new(&memory.image()).unwrap();
    assert_eq!(
        (names.path.capacity(), names.type_name.capacity()),
        (27, 38)
    );

    let buffer = Buffer { len: 4, ..CHECKED };
    let (answer, misused, changes) = exchange(&mut memory, |api| {
        api.buffer_write(Some(buffer), 1, Some(&[5]))
    });

    assert_eq!((answer, misused), (0, None));
    let change = Change {
        path: "Weigher.Telegrams2[-9]".into(),
        type_name: "ARRAY[9..12] OF BYTE".into(),
        offset: Some(1),
        bytes: vec![5],
    };
    assert_eq!(changes, [change]);
}

/// A structure `Step` of `size` bytes whose one member `a` is of type `held`.
fn step(held: u32, size: u32) -> LibraryType {
    LibraryType {
        name: "Step",
        kind: type_kind::STRUCT,
        size,
        members: vec![("a", held, 0, 0)],
        ..LibraryType::default()
    }
}

/// Adds a global that is shown as `Weigher` too, with a value of type `held` and `size` bytes. Its
/// canonical name is the sample's next string in the order of the symbol table, after `WEIGHER`.
fn global_of(library: &mut Library, held: u32, size: u32) {
    let weigher = library.variables[0];
    let names = [weigher.display, library.instances[0].path];
    library.variables.push(SymbolRecord {
        canonical: names[library.variables.len() - 1],
        type_index: held,
        size,
        ..weigher
    });
}

/// Adds a global whose value of type `held`, of `size` bytes, lies `steps` steps down.
fn global_down_to(library: &mut Library, steps: u32, held: u32, size: u32) {
    let first = TCP_CLIENT + u32::try_from(library.types.len()).unwrap();
    let inner = (1..steps).map(|next| step(first + next, size));
    library.types.extend(inner);
    library.types.push(step(held, size));
    global_of(library, first, size);
}

/// The one member of the structure `Telegram`, a name of 70 bytes.
const LONG_NAME: &str = "ANameThatIsLongerThanThePathOfThirtyThreeStepsWhichLeadsToItsStructure";

/// Specification 34 MEM-09 with NX-24: the room is made for the longest path that an exchange names,
/// which leads in 32 steps to the deepest instance and in one more to its member, whatever the types'
/// order. Worked by hand, from the 7 bytes of `Weigher` and the 2 of each `.a`:
/// - 32 steps to a `TcpClient` and `.Connected`: 7 + 32 × 2 + 10 = 81;
/// - a `Telegram` 33 steps down, further than an instance lies, and one that is a global itself, whose
///   path is the longest, with its name of 70 bytes and `[0]`: 7 + 1 + 70 + 3 = 81;
/// - a type that holds itself, which no build makes and the check does not refuse: 7 + 33 × 2 = 73.
///
/// Catches a member of the deepest instance whose name allocates in a scan, a type measured where it
/// lies too deep and never again, and a walk that does not end.
#[test]
fn the_room_for_the_names_reaches_the_member_of_the_deepest_instance() {
    let room = |change| {
        let bytes = sample_with_library(change, None);
        let image = Image::parse(&bytes).expect("the image reads");
        assert_eq!(image.check_tables(), Ok(()), "a kernel admits the image");
        Names::new(&image).expect("the names").path.capacity()
    };
    assert_eq!(LONG_NAME.len(), 70);

    let deepest = room(|library| {
        blocks(library);
        global_down_to(library, 32, TCP_CLIENT, 44);
    });
    let deeper = room(|library| {
        blocks(library);
        let telegram = TCP_CLIENT + u32::try_from(library.types.len()).unwrap();
        library.types.push(LibraryType {
            name: "Telegram",
            members: vec![(LONG_NAME, BYTES, 0, 0)],
            ..step(BYTES, 8)
        });
        global_down_to(library, 33, telegram, 8);
        global_of(library, telegram, 8);
    });
    let endless = room(|library| {
        blocks(library);
        let itself = TCP_CLIENT + u32::try_from(library.types.len()).unwrap();
        global_down_to(library, 1, itself, 8);
    });

    assert_eq!([deepest, deeper, endless], [81, 81, 73]);
}

/// Specification 44 §5.7: a change is named from the innermost symbol whose variable holds its place.
/// The 8 bytes at 116 have a symbol of their own here, after the one of `Weigher`, and with its name,
/// so that the path shows which of the two named them. Catches a search that starts at the variable
/// that holds everything and walks down its type at each change of a scan.
#[test]
fn a_change_is_named_from_the_innermost_symbol() {
    let own_symbol = |library: &mut Library| {
        blocks(library);
        library.variables.push(SymbolRecord {
            type_index: BYTES,
            offset: 116,
            size: 8,
            ..library.variables[0]
        });
    };
    let mut memory = Memory::with_buffer(global(116, 8));
    memory.image = sample_with_library(own_symbol, None);

    let (answer, misused, changes) = exchange(&mut memory, |api| {
        api.buffer_write(Some(CHECKED), 0, Some(&[5]))
    });

    assert_eq!((answer, misused), (0, None));
    assert_eq!(changes[0].path, "Weigher");
}

/// NX-26 and specification 34 MEM-09: in a cycle that no trace records nothing asks for the change of
/// a member or of a buffer, so a scan spends no time on its name. Catches a kernel that names every
/// write.
#[test]
fn a_cycle_that_no_trace_records_gets_no_change() {
    struct Untraced;
    impl CycleHooks for Untraced {
        fn on_library_change(&mut self, change: &ChangeRef<'_>) {
            panic!("a change that no trace takes: {change:?}");
        }
    }
    let mut memory = Memory::with_buffer(global(116, 8));
    let mut names = Names::new(&memory.image()).unwrap();
    let mut area = FamilyMemory::new(&memory.image(), 0).unwrap();
    let family = area.family();
    let program = Program {
        memory: &mut memory,
        names: &mut names,
        hooks: &mut Untraced,
    };
    let mut calls = Calls::new(
        invocation(part::EXCHANGE, 0),
        family.record,
        Some(program),
        family.queue,
        family.continues,
    );

    let answers = [
        calls.write(1, 2, Some(&[1, 2, 3, 4])),
        calls.buffer_write(Some(CHECKED), 0, Some(&[5])),
    ];

    assert_eq!((answers, calls.misuse), ([0; 2], None));
    assert_eq!(
        (&memory.globals[48..52], memory.globals[116]),
        (&[1, 2, 3, 4][..], 5)
    );
}

/// NX-28: a family's records keep their order, their instance, or none for the family, and their form
/// through the calls that stage them. Each takes its length rounded up to 8 and 8 bytes more: 5 bytes
/// take 16, 16 bytes take 24 and 16 more fill the queue of 64; then not even a record of no bytes
/// fits, and those before it stay. Catches a record that overwrites another or runs past the queue.
#[test]
fn records_are_staged_in_their_order_until_the_queue_is_full() {
    let mut memory = Memory::new();
    let mut area = FamilyMemory::new(&memory.image(), 0).unwrap();
    let (answers, misused, _) = as_part(&mut memory, &mut area, (part::EXCHANGE, 0), |api| {
        [
            api.stage(1, form::EVENT, Some(&[1, 2, 3, 4, 5])),
            api.stage(NO_INSTANCE, form::LINK_STATE, Some(&[7; 16])),
        ]
    });
    assert_eq!((answers, misused), ([0; 2], None));
    let retires = (part::LIFECYCLE, lifecycle::RETIRE);
    let (answers, misused, _) = as_part(&mut memory, &mut area, retires, |api| {
        [
            api.stage(0, form::LINK_REMOVAL, Some(&[8; 16])),
            api.stage(0, form::EVENT, Some(&[])),
        ]
    });
    assert_eq!(answers, [0, result::MISUSE]);
    assert_eq!(misused, misuse(7, 4, 0, Some(0)));
    let family = area.family();
    let staged = |instance, form, record| Staged {
        instance,
        form,
        record,
    };
    assert_eq!(
        family.staged().collect::<Vec<_>>(),
        [
            staged(Some(1), 2, &[1, 2, 3, 4, 5]),
            staged(None, 1, &[7; 16]),
            staged(Some(0), 3, &[8; 16]),
        ]
    );
}

/// NX-26, NX-28: the call that renumbers stages only handles to close, form 4, whose record is the
/// handle's number, 4 bytes.
#[test]
fn the_call_that_renumbers_stages_only_handles_to_close() {
    let renumbers = (part::EXCHANGE, exchange::RENUMBER);
    let stage = |form, record: &[u8]| {
        let mut memory = Memory::new();
        let mut area = FamilyMemory::new(&memory.image(), 0).unwrap();
        let (_, misused, _) = as_part(&mut memory, &mut area, renumbers, |api| {
            api.stage(NO_INSTANCE, form, Some(record))
        });
        misused
    };
    assert_eq!(stage(4, &[9, 0, 0, 0]), None);
    assert_eq!(stage(4, &[9, 0, 0]), misuse(7, 4, 3, None));
    assert_eq!(stage(1, &[9, 0, 0, 0]), misuse(7, 2, 1, None));
}

/// NX-25, NX-29: `continues` gives the number of the running program's instance that an instance
/// continues, and 2 for one that continues none, as every instance does before an online change.
#[test]
fn an_instance_continues_the_one_that_the_kernel_noted() {
    let mut memory = Memory::new();
    let mut area = FamilyMemory::new(&memory.image(), 0).unwrap();
    area.family().continues[1] = 5u32.to_ne_bytes();
    let mut numbers = [99; 2];
    let [first, second] = &mut numbers;
    let (answers, misused, _) = as_part(&mut memory, &mut area, (part::EXCHANGE, 0), |api| {
        [
            api.continues(0, Some(first)),
            api.continues(1, Some(second)),
        ]
    });
    assert_eq!((answers, misused), ([2, 0], None));
    assert_eq!(numbers, [99, 5]);
}
