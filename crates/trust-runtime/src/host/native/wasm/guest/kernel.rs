//! Host-driven PLC execution, compiled for wasm32v1-none with the generated program.
#![no_std]
#![deny(unsafe_op_in_unsafe_fn)]

use core::cell::RefCell;
use trust_plc_abi::{
    guest::{publish, sample, Binding},
    kernel::{read_real, without_debugger, Entry, RealReader},
    Cx, EntryFn, FaultCode, KernelApi,
};

#[cfg(any(not(target_arch = "wasm32"), target_feature = "atomics"))]
compile_error!("the guest requires single-threaded WebAssembly");

struct Reals;
impl RealReader for Reals {
    fn read(text: &[u8]) -> Result<f64, FaultCode> {
        core::str::from_utf8(text)
            .ok()
            .and_then(|s| s.parse().ok())
            .ok_or(FaultCode::TypeMismatch)
    }
}
static API: KernelApi = without_debugger(read_real::<Reals>);

// The Wasm module and its memory are private to one instance. The caller cannot share memory or
// start a second thread. RefCell also refuses access on reentry.
struct Instance(RefCell<Controller>);
// SAFETY: this crate only links into single-threaded Wasm with unshared memory, checked above.
unsafe impl Sync for Instance {}

#[repr(C, align(8))]
struct Controller {
    data: [u8; SIZE],
    now: i64,
    initialized: bool,
    open: bool,
    code: u32,
    stmt: u32,
    task: u32,
    entry: u32,
}

static INSTANCE: Instance = Instance(RefCell::new(Controller {
    data: [0; SIZE],
    now: 0,
    initialized: false,
    open: false,
    code: 0,
    stmt: u32::MAX,
    task: u32::MAX,
    entry: u32::MAX,
}));

fn access(operation: impl FnOnce(&mut Controller) -> i32) -> i32 {
    let Ok(mut state) = INSTANCE.0.try_borrow_mut() else {
        return -1;
    };
    if state.code != 0 {
        return state.code as i32;
    }
    operation(&mut state)
}

impl Controller {
    fn call(&mut self, entry: EntryFn, interval: i64) -> i32 {
        let mut cx = Cx::new(&API);
        for (index, (offset, length)) in AREAS.into_iter().enumerate() {
            cx.set_area(
                (index + 1) as u8,
                self.data.as_mut_ptr().wrapping_add(offset),
                length,
            );
        }
        cx.now_ns = self.now;
        cx.interval_ns = interval;
        cx.task = self.task;
        cx.budget = BUDGET;
        cx.depth = DEPTH;
        let code = Entry::from_fn(entry).call(&mut cx);
        if code != 0 {
            self.code = code;
            self.stmt = cx.fault.stmt;
        }
        code as i32
    }

    fn init(&mut self) -> i32 {
        if self.initialized {
            return -1;
        }
        self.initialized = true;
        initialize(&mut self.data);
        let code = self.call(trust_module::trust_entry_cold, 0);
        if code != 0 {
            return code;
        }
        self.commit()
    }

    fn begin(&mut self, now: i64) -> i32 {
        if !self.initialized || self.open || now < self.now {
            return -1;
        }
        self.now = now;
        self.open = true;
        for i in [0, 2] {
            let (start, length) = AREAS[i];
            let public = IMAGES[i];
            self.data
                .copy_within(public..public + length as usize, start);
        }
        // The OIP host can apply a force to a published output before a scan.
        for &(private, public, length) in OUTPUT_PORTS {
            self.data.copy_within(public..public + length, private);
        }
        if let Err(fault) = sample(&mut self.data, INPUTS) {
            self.code = fault as u32;
        }
        self.code as i32
    }

    fn run(&mut self, index: u32) -> i32 {
        if !self.open {
            return -1;
        }
        let Some(&(task, interval, entries)) = TASKS.get(index as usize) else {
            return -2;
        };
        self.task = task;
        for &(id, body) in entries {
            self.entry = id;
            let code = self.call(body, interval);
            if code != 0 {
                return code;
            }
        }
        self.task = u32::MAX;
        self.entry = u32::MAX;
        0
    }

    fn commit(&mut self) -> i32 {
        if let Err(fault) = publish(&mut self.data, OUTPUTS) {
            self.code = fault as u32;
            return self.code as i32;
        }
        for i in [1, 2] {
            let (start, length) = AREAS[i];
            self.data
                .copy_within(start..start + length as usize, IMAGES[i]);
        }
        for &(private, public, length) in OUTPUT_PORTS {
            self.data.copy_within(private..private + length, public);
        }
        self.open = false;
        0
    }

    fn end(&mut self) -> i32 {
        if !self.open {
            return -1;
        }
        self.commit()
    }
}
