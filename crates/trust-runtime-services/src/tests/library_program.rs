//! A program with library code for the tests of the cycle, of the loop and of a recording's
//! allocations (specification 44 §8.11): a hand-written debug image, with stand-ins for its body and
//! for its block family's exchange, operation and Stop.
//!
//! ```text
//! PROGRAM Main                                    (* the task Fast of 10 ms *)
//! VAR                                             (* its place in the instance area *)
//!     Count : USINT;                              (* 0: the body's copy of Client.Received *)
//!     Out AT %QX0.1 : BOOL;                       (* 1: the lowest bit of Count *)
//!     Client : TcpClient;                         (* 8, its RxBuffer bound to Telegram *)
//!     Telegram : ARRAY[0..7] OF BYTE;             (* 48 *)
//! END_VAR
//! Count := Client.Received; Out := Count.0;       (* one statement, on line 1 of main.st *)
//!
//! FUNCTION_BLOCK TcpClient                        (* of the family sockets of Comm *)
//! VAR_OUTPUT Received : USINT; END_VAR            (* member 0, at 0 *)
//! VAR Limit : USINT; END_VAR                      (* member 1, at 1 *)
//! VAR_IN_OUT RxBuffer : ARRAY[*] OF BYTE; END_VAR (* member 2, at 8 *)
//! ```

use alloc::boxed::Box;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::{Cell, RefCell};

use trust_plc_abi::kernel::{Entry, LibEntry, StandIn, LIBRARY_API};
use trust_plc_abi::library::{exchange, form, lifecycle, Buffer, LibCx};
use trust_plc_abi::module::{fault, run, stmt, GENERATION};
use trust_plc_abi::{Cx, FaultCode, KernelApi, RefValue, AREA_INSTANCES};
use trust_runtime_core::native::image::{
    type_kind, AreaRecord, CodeImage, EntryKind, EntryRecord, FamilyRecord, FileRecord, Image,
    ImageWriter, InstanceRecord, IoBindRecord, KindRecord, MemberDetail, MemoryFigure, Record,
    RetainRecord, SectionId, StmtRecord, StringPool, SymbolRecord, Target, TaskRecord, TypeRecord,
    AREA_HAS_INIT, NONE, SYMBOL_IN_OUT, SYMBOL_OUTPUT, SYMBOL_PROGRAM, TABLE_PREFIX_BYTES,
};
use trust_runtime_core::native::program::{Device, ModuleCode, NativeProgram};

macro_rules! entry {
    ($name:ident, $body:expr) => {
        #[cfg(target_arch = "x86_64")]
        extern "sysv64" fn $name(cx: *mut Cx) -> u32 {
            run(cx, $body)
        }
        #[cfg(not(target_arch = "x86_64"))]
        extern "C" fn $name(cx: *mut Cx) -> u32 {
            run(cx, $body)
        }
    };
}

entry!(copying, |cx, areas| {
    let view: &[Cell<u8>; 56] = areas.view(cx, AREA_INSTANCES)?;
    stmt(cx, 0)?;
    view[0].set(view[8].get());
    view[1].set(view[8].get() & 1);
    Ok(())
});

entry!(starting, |cx, _| {
    if INIT_FAULTS.get() {
        return Err(fault(cx, FaultCode::DivisionByZero, 0, 0, 0));
    }
    Ok(())
});

/// The module: the body at code offset 0, the exchange at 8, the operation at 12, the lifecycle at 24
/// and the initialization at 32.
pub struct Module;

impl ModuleCode for Module {
    fn entry(&self, offset: u32) -> Option<Entry> {
        match offset {
            0 => Some(Entry::from_fn(copying)),
            32 => Some(Entry::from_fn(starting)),
            _ => None,
        }
    }

    fn library_entry(&self, offset: u32) -> Option<LibEntry> {
        match offset {
            8 => Some(LibEntry::standing_in::<Counts>()),
            12 => Some(LibEntry::standing_in::<Operates>()),
            24 => Some(LibEntry::standing_in::<Stops>()),
            _ => None,
        }
    }
}

/// The exchange: it counts up `Received`, writes the count into the second byte of the variable that
/// `RxBuffer` names and stages it as its link's state. Once `Limit` is above 100, it then ends with
/// a division by zero of its block. An online change has nothing to renumber.
struct Counts;

impl StandIn for Counts {
    fn call(cx: &mut LibCx) -> u32 {
        if cx.call == exchange::RENUMBER {
            return 0;
        }
        let [mut count, mut limit] = [[0], [0]];
        let mut buffer = Buffer::default();
        let answers = [
            (LIBRARY_API.read)(cx, 0, 0, count.as_mut_ptr(), 1),
            (LIBRARY_API.read)(cx, 0, 1, limit.as_mut_ptr(), 1),
            (LIBRARY_API.buffer)(cx, 0, 2, &raw mut buffer),
        ];
        count[0] += 1;
        let writes = [
            (LIBRARY_API.write)(cx, 0, 0, count.as_ptr(), 1),
            (LIBRARY_API.buffer_write)(cx, &raw const buffer, 1, count.as_ptr(), 1),
            (LIBRARY_API.stage)(cx, 0, form::LINK_STATE, count.as_ptr(), 1),
        ];
        assert_eq!((answers, writes), ([0; 3], [0; 3]), "each call is done");
        if limit[0] > 100 {
            cx.fault.stmt = 0;
            return DIVISION_BY_ZERO;
        }
        0
    }
}

std::thread_local! {
    /// The calls of the operation: the reasons and the monotonic clock of each.
    pub static OPERATED: RefCell<Vec<(u32, i64)>> = const { RefCell::new(Vec::new()) };
    /// What the operation asks for: after how many nanoseconds it is to run again, and whether it
    /// has work left.
    pub static ASKS: Cell<(Option<i64>, bool)> = const { Cell::new((None, false)) };
    /// Whether the operation ends with a division by zero.
    pub static OPERATION_FAULTS: Cell<bool> = const { Cell::new(false) };
    /// Whether the initialization that a restart runs ends with a division by zero.
    pub static INIT_FAULTS: Cell<bool> = const { Cell::new(false) };
    /// What the Stop does; nothing when none is set.
    pub static AT_STOP: RefCell<Option<Stopping>> = const { RefCell::new(None) };
}

/// What a Stop does: it gets the monotonic clock and gives the code of its fault, 0 for none.
pub type Stopping = Box<dyn FnMut(i64) -> u32>;

/// The code of a division by zero.
pub const DIVISION_BY_ZERO: u32 = FaultCode::DivisionByZero as u32;

/// The operation: it notes its call and asks for what the test sets. No test needs 1,000 calls, so a
/// loop that never leaves the operation ends its test there and does not fill the memory.
struct Operates;

impl StandIn for Operates {
    fn call(cx: &mut LibCx) -> u32 {
        OPERATED.with_borrow_mut(|calls| {
            assert!(calls.len() < 1_000, "the loop does not leave the operation");
            calls.push((cx.call, cx.now_ns));
        });
        let (again_after, more) = ASKS.get();
        if let Some(after) = again_after {
            cx.deadline_ns = cx.now_ns + after;
        }
        cx.more = u32::from(more);
        if OPERATION_FAULTS.get() {
            DIVISION_BY_ZERO
        } else {
            0
        }
    }
}

/// The lifecycle: its Stop does what the test sets with [`AT_STOP`], and the end of the block stages the
/// removal of its link, which takes 16 of the queue's 24 bytes.
struct Stops;

impl StandIn for Stops {
    fn call(cx: &mut LibCx) -> u32 {
        if cx.call == lifecycle::RETIRE {
            let staged =
                (LIBRARY_API.stage)(cx, 0, form::LINK_REMOVAL, (&raw const cx.call).cast(), 4);
            assert_eq!(staged, 0, "the record is staged");
            return 0;
        }
        assert_eq!(cx.call, lifecycle::STOP);
        AT_STOP.with_borrow_mut(|stop| stop.as_mut().map_or(0, |stop| stop(cx.now_ns)))
    }
}

/// The program of `bytes`, [`image`]'s, calling the kernel functions `api`. Its tables are checked
/// as the admission checks them, which still refuses a program with library code (specification 44
/// §10.2, step 5).
pub fn program<'i>(bytes: &'i [u8], api: &'static KernelApi) -> NativeProgram<'i, Module> {
    let image = Image::parse(bytes).expect("the image reads");
    assert_eq!(image.check_tables(), Ok(()));
    let device = Device {
        target: Target::this_cpu().unwrap_or(Target::X86_64),
        program_memory: 1_000,
        task_stack: 4_096,
        max_statements: 1_000,
        trusted_keys: &[],
        components: &trust_runtime_core::components::Component::ALL,
        wall_clock: true,
    };
    NativeProgram::new(image, Module, &device, api).expect("the program is built")
}

/// The image of the program above. The types: `USINT` 0, `BOOL` 1, `BYTE` 2, `ARRAY[*] OF BYTE` 3 and
/// the reference to one 4, `TcpClient` 5, `ARRAY[0..7] OF BYTE` 6 and `Main` 7.
pub fn image() -> Vec<u8> {
    image_of("sockets", 1)
}

/// The image of the same program whose block the family `family` serves, with the version `version` of
/// its state, which converts from no other one.
pub fn image_of(family: &str, version: u32) -> Vec<u8> {
    let mut strings = StringPool::new();
    let mut writer = ImageWriter::new(
        Target::this_cpu().unwrap_or(Target::X86_64),
        u16::try_from(trust_plc_abi::INTERFACE_VERSION).unwrap(),
    );
    writer.module(CodeImage {
        code: vec![0; 64],
        rodata: Vec::new(),
        rodata_distance: 64,
    });
    let entry = |kind: EntryKind, code_offset| EntryRecord {
        kind: kind as u32,
        index: 0,
        code_offset,
    };
    writer.table(
        &[
            entry(EntryKind::ProgramBody, 0),
            entry(EntryKind::ColdInit, 32),
            entry(EntryKind::LibraryExchange, 8),
            entry(EntryKind::LibraryOperation, 12),
            entry(EntryKind::LibraryLifecycle, 24),
        ],
        &[],
    );
    let areas = [1, 1, 0, 0, 0, 56];
    let areas = (1..).zip(areas).map(|(id, length)| AreaRecord {
        id,
        length,
        alignment: 8,
        flags: if id == 6 { AREA_HAS_INIT } else { 0 },
        init_offset: 0,
    });
    writer.table(&areas.collect::<Vec<_>>(), &[]);
    // What the call `Client(RxBuffer := Telegram)` leaves in the block: the reference and both
    // bounds of the array (specification 44 §7.3).
    let telegram = RefValue {
        area: AREA_INSTANCES,
        kind: RefValue::VARIABLE,
        generation: GENERATION,
        offset: 48,
        extent: 8,
        position: 0,
    };
    let mut memory = vec![0; 56];
    memory[16..32].copy_from_slice(&telegram.to_bytes());
    memory[40..48].copy_from_slice(&7i64.to_le_bytes());
    writer.section(SectionId::Init, memory);
    writer.table(
        &[TaskRecord {
            name: strings.add("Fast"),
            interval_ns: 10_000_000,
            priority: 1,
            single: NONE,
            program_count: 1,
            program_first: 0,
            flags: 0,
        }],
        &0u32.to_le_bytes(),
    );
    // `Main.Out`, the fifth symbol, at `%QX0.1`.
    let out = IoBindRecord {
        symbol: 4,
        area: 2,
        size: 0,
        byte: 0,
        bit: 1,
        kind: 0,
        flags: 0,
    };
    writer.table(&[out], &[]);
    write_names(&mut writer, &mut strings, family, version);
    writer.section(SectionId::Strings, strings.into_bytes());
    writer.finish().expect("the image builds")
}

/// The symbols, after the one of the POU's sources, the types, the block family, the body's statement
/// with its file, and the other tables that every image has.
fn write_names(writer: &mut ImageWriter, strings: &mut StringPool, family: &str, version: u32) {
    let mut symbol = |canonical, display, type_index, offset, size| SymbolRecord {
        canonical: strings.add(canonical),
        display: strings.add(display),
        type_index,
        area: 6,
        flags: 0,
        noinit: false,
        hidden: false,
        owner: 0,
        offset,
        size,
        parent: 1,
        pou: NONE,
    };
    let sources = SymbolRecord {
        area: 0,
        parent: NONE,
        pou: 0,
        ..symbol("@MAIN", "Main", 0, 0, 0)
    };
    let main = SymbolRecord {
        flags: SYMBOL_PROGRAM,
        parent: NONE,
        pou: 0,
        ..symbol("MAIN", "Main", 7, 0, 56)
    };
    let symbols = [
        sources,
        main,
        symbol("MAIN.CLIENT", "Main.Client", 5, 8, 40),
        symbol("MAIN.COUNT", "Main.Count", 0, 0, 1),
        symbol("MAIN.OUT", "Main.Out", 1, 1, 1),
        symbol("MAIN.TELEGRAM", "Main.Telegram", 6, 48, 8),
    ];
    writer.table(&symbols, &[]);
    write_types(writer, strings);
    let [library, name, path] = ["Comm", family, "Main.Client"].map(|text| strings.add(text));
    let sockets = FamilyRecord {
        library,
        name,
        version,
        converts_from: u32::MAX,
        shared_bytes: 16,
        instance_bytes: 8,
        alignment: 8,
        queue_bytes: 24,
        largest_record: 16,
        diagnosis: 0,
        exchange_stack: 256,
        operation_stack: 256,
        first_kind: 0,
        kinds: 1,
        first_instance: 0,
        instances: 1,
    };
    writer.table(&[sockets], &[]);
    let client = KindRecord {
        family: 0,
        type_index: 5,
        reserved: 0,
    };
    writer.table(&[client], &[]);
    let instance = InstanceRecord {
        family: 0,
        kind: 0,
        path,
        type_index: 5,
        area: 6,
        offset: 8,
        variable: 2,
        reserved: 0,
    };
    writer.table(&[instance], &[]);
    let statement = StmtRecord {
        file: 0,
        pou: 0,
        start_line: 1,
        start_column: 1,
        end_line: 1,
        end_column: 26,
    };
    writer.table(&[statement], &[]);
    writer.table::<RetainRecord>(&[], &[]);
    let file = FileRecord {
        label: strings.add("main.st"),
        source_offset: NONE,
        source_length: 0,
    };
    writer.table(&[file], &[]);
    let figure = MemoryFigure {
        areas: 120,
        stack: 64,
        bookkeeping: 24,
        total: 208,
        ..MemoryFigure::default()
    };
    writer.section(SectionId::MemFig, figure.bytes().to_vec());
}

/// The eight types and their details (specification 44 §5.8).
fn write_types(writer: &mut ImageWriter, strings: &mut StringPool) {
    let [received, limit, rx_buffer, count, out, client, telegram] = [
        "Received", "Limit", "RxBuffer", "Count", "Out", "Client", "Telegram",
    ]
    .map(|name| strings.add(name));
    let base = TABLE_PREFIX_BYTES + 8 * TypeRecord::BYTES;
    let mut details: Vec<u8> = Vec::new();
    let mut types = Vec::new();
    let mut add = |kind, name: &str, size, alignment, count, detail: &[u8]| {
        types.push(TypeRecord {
            kind,
            name: strings.add(name),
            size,
            alignment,
            detail: if detail.is_empty() {
                0
            } else {
                u32::try_from(base + details.len()).unwrap()
            },
            count,
        });
        details.extend_from_slice(detail);
    };
    let words = |words: [u32; 2]| words.map(u32::to_le_bytes).concat();
    let array = |element: u32, upper: i64| {
        let bounds = [0, upper].map(i64::to_le_bytes).concat();
        [words([element, 0]), bounds].concat()
    };
    add(type_kind::USINT, "USINT", 1, 1, 0, &[]);
    add(type_kind::BOOL, "BOOL", 1, 1, 0, &[]);
    add(type_kind::BYTE, "BYTE", 1, 1, 0, &[]);
    add(type_kind::ARRAY, "", 0, 1, 1, &array(2, i64::MAX));
    add(type_kind::REFERENCE, "", 32, 8, 0, &words([3, 0]));
    let member = |name, type_index, offset, flags: u8| {
        MemberDetail {
            name,
            type_index,
            offset,
            flags: u32::from(flags),
        }
        .bytes()
    };
    let block = [
        member(received, 0, 0, SYMBOL_OUTPUT),
        member(limit, 0, 1, 0),
        member(rx_buffer, 4, 8, SYMBOL_IN_OUT),
    ];
    // A function block's detail names its base, none, and its interfaces, none, after its members.
    let block = [block.as_flattened(), &words([NONE, 0])].concat();
    add(type_kind::FUNCTION_BLOCK, "TcpClient", 40, 8, 3, &block);
    add(type_kind::ARRAY, "", 8, 1, 1, &array(2, 7));
    let main = [
        member(count, 0, 0, 0),
        member(out, 1, 1, 0),
        member(client, 5, 8, 0),
        member(telegram, 6, 48, 0),
    ];
    add(type_kind::PROGRAM, "Main", 56, 8, 4, main.as_flattened());
    writer.table(&types, &details);
}
