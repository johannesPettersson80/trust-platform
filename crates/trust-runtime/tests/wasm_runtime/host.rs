//! A host of the WebAssembly runtime for the tests, on Wasmi: every import of the host interface,
//! version 1 (specification 44 NX-19), over memory of the test's own.
//!
//! The host does not block: `wait_until_ns` returns at once, and the test moves the monotonic clock
//! itself (`advance`), so that every run is the same. Storage outlives an instance, as the
//! specification asks: [`Host::reboot`] boots a new instance on the same areas.

use std::collections::VecDeque;
use std::ops::Range;

use wasmi::{
    Caller, Engine, Extern, Global, Instance, Linker, Memory, Module, Mutability, Nullable, Ref,
    Store, Table, Val,
};

/// The bytes of each settings and pairing sector (NX-19).
const SECTOR_BYTES: usize = 4_096;

/// What a test reads of the instance's work.
#[derive(Debug)]
pub struct HostState {
    /// The eight storage areas: two program slots, two checkpoint slots, and two sectors each of the
    /// device settings and the pairings.
    pub areas: Vec<Vec<u8>>,
    /// The monotonic clock in nanoseconds, which only the test moves.
    pub clock_ns: u64,
    /// The wall clock in milliseconds since the Unix epoch, or none.
    pub utc_ms: Option<i64>,
    /// The deadline of the last wait that returned early, which the test may advance to.
    pub deadline_ns: Option<u64>,
    /// The events for the instance: one for each request given.
    pub wakes: u32,
    /// The requests not yet received, each with its client's 19 bytes.
    pub requests: VecDeque<(Vec<u8>, [u8; 19])>,
    /// The replies sent, oldest first.
    pub replies: VecDeque<Vec<u8>>,
    /// The input image the next scan reads.
    pub inputs: Vec<u8>,
    /// The last output image, and whether it was the safe state's.
    pub outputs: Option<(Vec<u8>, bool)>,
    /// The watchdog's interval in milliseconds, once the instance set it.
    pub watchdog_ms: Option<u32>,
    /// The feeds of the watchdog.
    pub feeds: u64,
    /// Whether the instance asked to be reset.
    pub reset: bool,
    /// The instance's diagnostics.
    pub log: Vec<String>,
    /// The modules bound, by the first slot of their entries: the module's instance and its slots.
    pub bound: Vec<Bound>,
    /// The table's released slots, in order, none touching another, which the next `bind` takes
    /// before it grows the table (NX-19).
    pub free: Vec<Range<u64>>,
    /// Programs over bytes that were not erased, which a store of a chip's flash never makes.
    pub overwrites: u32,
    random: u64,
}

/// A program's module that the host bound.
#[derive(Debug)]
pub struct Bound {
    /// The first slot of its entries, which `bind` returned.
    pub first: u32,
    /// The slots it holds: its own table entries and its entries.
    pub slots: std::ops::Range<u64>,
    /// Whether `unbind` released it.
    pub released: bool,
}

impl HostState {
    fn new(areas: Vec<Vec<u8>>) -> Self {
        Self {
            areas,
            clock_ns: 0,
            utc_ms: None,
            deadline_ns: None,
            wakes: 0,
            requests: VecDeque::new(),
            replies: VecDeque::new(),
            inputs: Vec::new(),
            outputs: None,
            watchdog_ms: None,
            feeds: 0,
            reset: false,
            log: Vec::new(),
            bound: Vec::new(),
            free: Vec::new(),
            overwrites: 0,
            random: 0x2545_f491_4f6c_dd1d,
        }
    }
}

/// The storage of a new device: every byte erased.
pub fn erased_storage(program: usize, checkpoint: usize) -> Vec<Vec<u8>> {
    [program, program, checkpoint, checkpoint]
        .into_iter()
        .chain([SECTOR_BYTES; 4])
        .map(|bytes| vec![0xff; bytes])
        .collect()
}

/// One instance of the runtime in its own store.
pub struct Host {
    module: Module,
    store: Store<HostState>,
    instance: Instance,
}

impl std::fmt::Debug for Host {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Host")
            .field("state", self.state())
            .finish_non_exhaustive()
    }
}

impl Host {
    /// Instantiates `module` on `areas` and boots it with `cause` and boot count `boot`; the
    /// program and checkpoint slots are as long as the first and third area.
    pub fn boot(module: &Module, areas: Vec<Vec<u8>>, cause: u32, boot: u32) -> Self {
        let program = u32::try_from(areas[0].len()).expect("a slot's bytes");
        let checkpoint = u32::try_from(areas[2].len()).expect("a slot's bytes");
        let mut store = Store::new(module.engine(), HostState::new(areas));
        let instance = imports(module.engine())
            .instantiate_and_start(&mut store, module)
            .expect("the runtime's module instantiates");
        let mut host = Self {
            module: module.clone(),
            store,
            instance,
        };
        // A host reads the interface's version before anything else (NX-20).
        let version = host.call::<i32>("trust_interface_version");
        assert_eq!(
            version, 1,
            "the instance implements host interface version {version}; this host implements 1"
        );
        let booted = host
            .instance
            .get_typed_func::<(u64, u32, u32, u32, u32), i32>(&host.store, "trust_boot")
            .expect("trust_boot")
            .call(&mut host.store, (0x1234, boot, cause, program, checkpoint))
            .expect("trust_boot runs");
        assert_eq!(booted, 0, "trust_boot: {:?}", host.state().log);
        host
    }

    /// The instance that boots after this one ended, on the same storage, as the host's next
    /// start with `cause`.
    pub fn reboot(self, cause: u32, boot: u32) -> Self {
        let module = self.module.clone();
        let areas = self.store.into_data().areas;
        Self::boot(&module, areas, cause, boot)
    }

    /// The host's records.
    pub fn state(&self) -> &HostState {
        self.store.data()
    }

    /// The host's records, to change the inputs or the clock.
    pub fn state_mut(&mut self) -> &mut HostState {
        self.store.data_mut()
    }

    /// Calls the export `name` with no arguments.
    pub fn call<R: wasmi::WasmResults>(&mut self, name: &str) -> R {
        self.instance
            .get_typed_func::<(), R>(&self.store, name)
            .unwrap_or_else(|error| panic!("{name}: {error}"))
            .call(&mut self.store, ())
            .unwrap_or_else(|error| panic!("{name} traps: {error}; log {:?}", self.state().log))
    }

    /// `trust_boot` with `args`, as a host that calls it a second time would.
    pub fn call_boot(&mut self, args: (u64, u32, u32, u32, u32)) -> i32 {
        self.instance
            .get_typed_func::<(u64, u32, u32, u32, u32), i32>(&self.store, "trust_boot")
            .expect("trust_boot")
            .call(&mut self.store, args)
            .expect("trust_boot runs")
    }

    /// `trust_simulation(speed)`.
    pub fn simulation(&mut self, speed: u32) -> i32 {
        self.instance
            .get_typed_func::<u32, i32>(&self.store, "trust_simulation")
            .expect("trust_simulation")
            .call(&mut self.store, speed)
            .expect("trust_simulation runs")
    }

    /// One `trust_poll`, which must succeed.
    pub fn poll(&mut self) {
        let result: i32 = self.call("trust_poll");
        assert_eq!(result, 0, "trust_poll: {:?}", self.state().log);
    }

    /// Moves the monotonic clock to the deadline the last wait named, if that lies ahead and at
    /// most `limit_ns` ahead; whether it moved.
    pub fn advance_to_deadline(&mut self, limit_ns: u64) -> bool {
        let state = self.state_mut();
        match state.deadline_ns.take() {
            Some(deadline)
                if deadline > state.clock_ns && deadline - state.clock_ns <= limit_ns =>
            {
                state.clock_ns = deadline;
                true
            }
            _ => false,
        }
    }

    /// Runs the instance for `ns` of its monotonic time: a pass, then the clock moved to the
    /// deadline of the pass's wait, until the time has passed or the instance asked to be reset. A
    /// pass that named no deadline ahead is followed by another pass at the same time.
    pub fn run_for(&mut self, ns: u64) {
        let end = self.state().clock_ns + ns;
        let mut passes_without_time = 0;
        loop {
            self.poll();
            let state = self.state_mut();
            // A host ends the instance that asked to be reset (NX-19, `reset`).
            if state.clock_ns >= end || state.reset {
                return;
            }
            match state.deadline_ns.take() {
                Some(deadline) if deadline > state.clock_ns => {
                    state.clock_ns = deadline.min(end);
                    passes_without_time = 0;
                }
                _ => {
                    passes_without_time += 1;
                    assert!(
                        passes_without_time < 10_000,
                        "the instance passes without waiting: {:?}",
                        state.log
                    );
                }
            }
        }
    }
}

/// The instance's memory, which every pointer of the interface points into.
fn memory(caller: &Caller<'_, HostState>) -> Memory {
    match caller.get_export("memory") {
        Some(Extern::Memory(memory)) => memory,
        _ => panic!("the runtime's module exports no memory"),
    }
}

/// The instance's function table, where the host binds a program's entries.
fn table(caller: &Caller<'_, HostState>) -> Table {
    match caller.get_export("__indirect_function_table") {
        Some(Extern::Table(table)) => table,
        _ => panic!("the runtime's module exports no table"),
    }
}

fn read_bytes(caller: &Caller<'_, HostState>, ptr: u32, len: u32) -> Vec<u8> {
    let mut bytes = vec![0; len as usize];
    memory(caller)
        .read(caller, ptr as usize, &mut bytes)
        .expect("a range the instance owns");
    bytes
}

fn write_bytes(caller: &mut Caller<'_, HostState>, ptr: u32, bytes: &[u8]) {
    memory(caller)
        .write(&mut *caller, ptr as usize, bytes)
        .expect("a range the instance owns");
}

/// The bytes `offset..offset + len` of an area.
fn range(offset: u32, len: u32) -> std::ops::Range<usize> {
    offset as usize..offset as usize + len as usize
}

/// The imports of the interface, version 1.
fn imports(engine: &Engine) -> Linker<HostState> {
    let mut linker = Linker::new(engine);
    linker
        .func_wrap("trust", "monotonic_ns", |caller: Caller<'_, HostState>| {
            caller.data().clock_ns
        })
        .and_then(|linker| {
            linker.func_wrap("trust", "utc_ms", |caller: Caller<'_, HostState>| {
                caller.data().utc_ms.unwrap_or(-1)
            })
        })
        .and_then(|linker| {
            linker.func_wrap("trust", "wake_count", |caller: Caller<'_, HostState>| {
                caller.data().wakes
            })
        })
        .and_then(|linker| {
            linker.func_wrap(
                "trust",
                "wait_until_ns",
                |mut caller: Caller<'_, HostState>, deadline: u64, observed: u32| -> i32 {
                    let state = caller.data_mut();
                    if state.wakes != observed || !state.requests.is_empty() {
                        return 0;
                    }
                    if deadline <= state.clock_ns {
                        return 1;
                    }
                    // A host that does not block returns at once (NX-19); the test moves the clock.
                    state.deadline_ns = Some(deadline);
                    0
                },
            )
        })
        .and_then(|linker| {
            linker.func_wrap(
                "trust",
                "watchdog",
                |mut caller: Caller<'_, HostState>, ms: u32| -> i32 {
                    caller.data_mut().watchdog_ms = Some(ms);
                    0
                },
            )
        })
        .and_then(|linker| {
            linker.func_wrap("trust", "feed", |mut caller: Caller<'_, HostState>| {
                caller.data_mut().feeds += 1;
            })
        })
        .expect("the clock and watchdog imports");
    io_imports(&mut linker);
    storage_imports(&mut linker);
    module_imports(&mut linker);
    linker
}

/// The process image, the control link, the random source, `reset` and `diagnostic`.
fn io_imports(linker: &mut Linker<HostState>) {
    linker
        .func_wrap(
            "trust",
            "inputs",
            |mut caller: Caller<'_, HostState>, ptr: u32, len: u32| -> i32 {
                let mut image = caller.data().inputs.clone();
                image.resize(len as usize, 0);
                write_bytes(&mut caller, ptr, &image);
                0
            },
        )
        .and_then(|linker| {
            linker.func_wrap(
                "trust",
                "outputs",
                |mut caller: Caller<'_, HostState>, ptr: u32, len: u32, safe: u32| -> i32 {
                    let image = read_bytes(&caller, ptr, len);
                    caller.data_mut().outputs = Some((image, safe == 1));
                    0
                },
            )
        })
        .and_then(|linker| {
            linker.func_wrap(
                "trust",
                "receive",
                |mut caller: Caller<'_, HostState>, ptr: u32, capacity: u32, peer: u32| -> u32 {
                    let Some((request, client)) = caller.data_mut().requests.pop_front() else {
                        return 0;
                    };
                    let len = u32::try_from(request.len()).expect("a request's length");
                    if len <= capacity {
                        write_bytes(&mut caller, ptr, &request);
                    }
                    write_bytes(&mut caller, peer, &client);
                    len
                },
            )
        })
        .and_then(|linker| {
            linker.func_wrap(
                "trust",
                "send",
                |mut caller: Caller<'_, HostState>, ptr: u32, len: u32| -> i32 {
                    let reply = read_bytes(&caller, ptr, len);
                    caller.data_mut().replies.push_back(reply);
                    0
                },
            )
        })
        .and_then(|linker| {
            linker.func_wrap(
                "trust",
                "random",
                |mut caller: Caller<'_, HostState>, ptr: u32, len: u32| {
                    // A test's generator, the same in every run; a host's own source is a
                    // cryptographic one (NX-19).
                    let mut bytes = vec![0; len as usize];
                    let state = caller.data_mut();
                    for byte in &mut bytes {
                        state.random ^= state.random << 13;
                        state.random ^= state.random >> 7;
                        state.random ^= state.random << 17;
                        *byte = state.random.to_le_bytes()[0];
                    }
                    write_bytes(&mut caller, ptr, &bytes);
                },
            )
        })
        .and_then(|linker| {
            linker.func_wrap("trust", "reset", |mut caller: Caller<'_, HostState>| {
                caller.data_mut().reset = true;
            })
        })
        .and_then(|linker| {
            linker.func_wrap(
                "trust",
                "diagnostic",
                |mut caller: Caller<'_, HostState>, ptr: u32, len: u32| {
                    let text = String::from_utf8_lossy(&read_bytes(&caller, ptr, len)).into_owned();
                    caller.data_mut().log.push(text);
                },
            )
        })
        .expect("the I/O imports");
}

/// The eight storage areas, kept as they are written: a new area reads `0xff`, and the instance
/// programs and erases the areas as a flash does (NX-19).
fn storage_imports(linker: &mut Linker<HostState>) {
    linker
        .func_wrap(
            "trust",
            "read",
            |mut caller: Caller<'_, HostState>,
             area: u32,
             offset: u32,
             ptr: u32,
             len: u32|
             -> i32 {
                let Some(bytes) = caller
                    .data()
                    .areas
                    .get(area as usize)
                    .and_then(|bytes| bytes.get(range(offset, len)))
                    .map(<[u8]>::to_vec)
                else {
                    return 1;
                };
                write_bytes(&mut caller, ptr, &bytes);
                0
            },
        )
        .and_then(|linker| {
            linker.func_wrap(
                "trust",
                "write",
                |mut caller: Caller<'_, HostState>,
                 area: u32,
                 offset: u32,
                 ptr: u32,
                 len: u32|
                 -> i32 {
                    let bytes = read_bytes(&caller, ptr, len);
                    let state = caller.data_mut();
                    let Some(target) = state
                        .areas
                        .get_mut(area as usize)
                        .and_then(|area| area.get_mut(range(offset, len)))
                    else {
                        return 1;
                    };
                    // A write of anything but an erase's 0xff over bytes that were not erased is a
                    // program over written bytes: a store that makes one is counted, and the test
                    // expects none.
                    let erase = bytes.iter().all(|byte| *byte == 0xff);
                    let overwrote = !erase && target.iter().any(|old| *old != 0xff);
                    state.overwrites += u32::from(overwrote);
                    target.copy_from_slice(&bytes);
                    0
                },
            )
        })
        .expect("the storage imports");
}

/// `bind` and `unbind`: a program's module instantiated in the instance's memory and table, its
/// entries in the slots after its own (NX-18, NX-19).
fn module_imports(linker: &mut Linker<HostState>) {
    linker
        .func_wrap(
            "trust",
            "bind",
            |mut caller: Caller<'_, HostState>,
             code: u32,
             len: u32,
             data: u32,
             stack: u32,
             slots: u32,
             alignment: u32,
             count: u32|
             -> u32 {
                let bytes = read_bytes(&caller, code, len);
                match bind(&mut caller, &bytes, data, stack, slots, alignment, count) {
                    Ok(first) => first,
                    Err(why) => {
                        caller.data_mut().log.push(format!("bind: {why}"));
                        0
                    }
                }
            },
        )
        .and_then(|linker| {
            linker.func_wrap(
                "trust",
                "unbind",
                |mut caller: Caller<'_, HostState>, first: u32| {
                    let table = table(&caller);
                    let slots = caller
                        .data_mut()
                        .bound
                        .iter_mut()
                        .find(|bound| bound.first == first && !bound.released)
                        .map(|bound| {
                            bound.released = true;
                            bound.slots.clone()
                        })
                        .expect("unbind names a bound module");
                    release_slots(&mut caller, table, slots);
                },
            )
        })
        .expect("the module imports");
}

/// Where `bind` puts a module: the slot of its own table entries, the slot of its first entry, its
/// number of entries, and the addresses of its data and of its stack's top.
struct Placement {
    base: u64,
    first: u64,
    count: u32,
    data: u32,
    stack: u32,
}

fn bind(
    caller: &mut Caller<'_, HostState>,
    module: &[u8],
    data: u32,
    stack: u32,
    slots: u32,
    alignment: u32,
    count: u32,
) -> Result<u32, String> {
    let engine = caller.engine().clone();
    let module = Module::new(&engine, module).map_err(|error| error.to_string())?;
    let table = table(caller);
    // The module's own entries at a slot aligned as it asks, its exports after them, in slots
    // released before the table grows (NX-19). A bind that fails releases them again.
    let taken = take_slots(
        caller,
        table,
        u64::from(slots) + u64::from(count),
        u64::from(alignment.max(1)),
    )?;
    let placement = Placement {
        base: taken.start,
        first: taken.start + u64::from(slots),
        count,
        data,
        stack,
    };
    match instantiate(caller, &module, &placement) {
        Ok(first) => {
            caller.data_mut().bound.push(Bound {
                first,
                slots: taken,
                released: false,
            });
            Ok(first)
        }
        Err(why) => {
            release_slots(caller, table, taken);
            Err(why)
        }
    }
}

/// Instantiates `module` in the instance's memory and table at `placement`, and installs its
/// entries; gives the slot of the first.
fn instantiate(
    caller: &mut Caller<'_, HostState>,
    module: &Module,
    placement: &Placement,
) -> Result<u32, String> {
    let engine = caller.engine().clone();
    let table = table(caller);
    let memory = memory(caller);
    let mut program = Linker::<HostState>::new(&engine);
    let base_global = Global::new(
        &mut *caller,
        Val::I32(i32::try_from(placement.base).map_err(|error| error.to_string())?),
        Mutability::Const,
    );
    let memory_base = Global::new(
        &mut *caller,
        Val::I32(placement.data.cast_signed()),
        Mutability::Const,
    );
    let stack_pointer = Global::new(
        &mut *caller,
        Val::I32(placement.stack.cast_signed()),
        Mutability::Var,
    );
    program
        .define("env", "memory", memory)
        .and_then(|linker| linker.define("env", "__indirect_function_table", table))
        .and_then(|linker| linker.define("env", "__memory_base", memory_base))
        .and_then(|linker| linker.define("env", "__table_base", base_global))
        .and_then(|linker| linker.define("env", "__stack_pointer", stack_pointer))
        .map_err(|error| error.to_string())?;
    let instance = program
        .instantiate_and_start(&mut *caller, module)
        .map_err(|error| error.to_string())?;
    for entry in 0..placement.count {
        let function = instance
            .get_func(&*caller, &format!("trust_entry_{entry}"))
            .ok_or_else(|| format!("no trust_entry_{entry}"))?;
        table
            .set(
                &mut *caller,
                placement.first + u64::from(entry),
                Ref::Func(Nullable::Val(function)),
            )
            .map_err(|error| error.to_string())?;
    }
    u32::try_from(placement.first).map_err(|error| error.to_string())
}

/// Takes `count` slots of `table` at a multiple of `alignment`: from the first released range that
/// holds them, or from the released range at the table's end and the slots the table grows by, or
/// after the table's end (NX-19).
fn take_slots(
    caller: &mut Caller<'_, HostState>,
    table: Table,
    count: u64,
    alignment: u64,
) -> Result<Range<u64>, String> {
    let length = table.size(&*caller);
    let aligned = |slot: u64| slot.div_ceil(alignment) * alignment;
    let free = &caller.data().free;
    let at = free
        .iter()
        .position(|range| aligned(range.start) + count <= range.end || range.end == length);
    let range = at.map_or(length..length, |at| free[at].clone());
    let base = aligned(range.start);
    let taken = base + count;
    // Grows first: a table at its maximum refuses, and the released ranges stay as they were.
    if taken > length {
        table
            .grow(&mut *caller, taken - length, Ref::Func(Nullable::Null))
            .map_err(|error| error.to_string())?;
    }
    let rest = [range.start..base, taken..range.end]
        .into_iter()
        .filter(|piece| !piece.is_empty());
    let free = &mut caller.data_mut().free;
    match at {
        Some(at) => {
            free.splice(at..=at, rest);
        }
        None => free.extend(rest),
    }
    Ok(base..taken)
}

/// Empties `slots` of `table` and keeps them as released, joined with the released ranges they
/// touch (NX-19).
fn release_slots(caller: &mut Caller<'_, HostState>, table: Table, slots: Range<u64>) {
    for slot in slots.clone() {
        table
            .set(&mut *caller, slot, Ref::Func(Nullable::Null))
            .expect("a bound slot");
    }
    let free = &mut caller.data_mut().free;
    free.push(slots);
    free.sort_by_key(|range| range.start);
    let mut joined: Vec<Range<u64>> = Vec::with_capacity(free.len());
    for range in free.drain(..).filter(|range| !range.is_empty()) {
        match joined.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => joined.push(range),
        }
    }
    *free = joined;
}
