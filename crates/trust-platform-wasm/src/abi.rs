//! The host interface, version 1 (specification 44 NX-19): every function the instance imports from
//! its host and every function it exports, and nothing else. It is the crate's only unsafe code,
//! registered whole in `xtask/config/full_map_policy.json`.
//!
//! The imports that take only numbers are declared `safe`. Each import that takes a pointer is
//! called from one wrapper below, with the pointer and length of a live Rust slice: on the
//! interface's contract the host reads or writes only those bytes, only during the call, and never
//! calls the instance from inside an import.

use trust_plc_abi::kernel::{Entry, LibEntry};

#[link(wasm_import_module = "trust")]
unsafe extern "C" {
    safe fn monotonic_ns() -> u64;
    safe fn utc_ms() -> i64;
    safe fn wake_count() -> u32;
    safe fn wait_until_ns(deadline: u64, observed: u32) -> i32;
    safe fn watchdog(ms: u32) -> i32;
    safe fn feed();
    fn inputs(ptr: *mut u8, len: usize) -> i32;
    fn outputs(ptr: *const u8, len: usize, safe: u32) -> i32;
    fn receive(ptr: *mut u8, capacity: usize, peer: *mut u8) -> usize;
    fn send(ptr: *const u8, len: usize) -> i32;
    fn read(area: u32, offset: u32, ptr: *mut u8, len: usize) -> i32;
    fn write(area: u32, offset: u32, ptr: *const u8, len: usize) -> i32;
    fn random(ptr: *mut u8, len: usize);
    fn bind(
        code: *const u8,
        len: usize,
        data: usize,
        stack: usize,
        slots: u32,
        alignment: u32,
        count: u32,
    ) -> u32;
    safe fn unbind(first: u32);
    safe fn reset();
    fn diagnostic(ptr: *const u8, len: usize);
}

/// `monotonic_ns`.
pub(crate) fn clock_ns() -> u64 {
    monotonic_ns()
}

/// `utc_ms`.
pub(crate) fn wall_clock_ms() -> i64 {
    utc_ms()
}

/// `wake_count`.
pub(crate) fn wake_events() -> u32 {
    wake_count()
}

/// `wait_until_ns`.
pub(crate) fn wait_until(deadline_ns: u64, observed: u32) -> i32 {
    wait_until_ns(deadline_ns, observed)
}

/// `watchdog`: whether the host takes the interval.
pub(crate) fn set_watchdog(ms: u32) -> bool {
    watchdog(ms) == 0
}

/// `feed`.
pub(crate) fn feed_watchdog() {
    feed();
}

/// `inputs`: whether the host filled the input image.
pub(crate) fn read_inputs(image: &mut [u8]) -> bool {
    // SAFETY: the host writes only the slice's bytes, during the call (NX-19).
    unsafe { inputs(image.as_mut_ptr(), image.len()) == 0 }
}

/// `outputs`: whether the host took the output image, the safe state's when `safe_state`.
pub(crate) fn write_outputs(image: &[u8], safe_state: bool) -> bool {
    // SAFETY: the host reads only the slice's bytes, during the call (NX-19).
    unsafe { outputs(image.as_ptr(), image.len(), u32::from(safe_state)) == 0 }
}

/// `receive`: the length of the request now in `buffer`, with its client in `peer`.
pub(crate) fn receive_request(
    buffer: &mut [u8],
    peer: &mut [u8; crate::interface::PEER_BYTES],
) -> usize {
    // SAFETY: the host writes at most the buffer's bytes and the peer's 19, during the call
    // (NX-19).
    unsafe { receive(buffer.as_mut_ptr(), buffer.len(), peer.as_mut_ptr()) }
}

/// `send`: whether the host sent the reply.
pub(crate) fn send_reply(reply: &[u8]) -> bool {
    // SAFETY: the host reads only the slice's bytes, during the call (NX-19).
    unsafe { send(reply.as_ptr(), reply.len()) == 0 }
}

/// `read`: whether the host filled `bytes` from `area` at `offset`.
pub(crate) fn read_area(area: u32, offset: u32, bytes: &mut [u8]) -> bool {
    // SAFETY: the host writes only the slice's bytes, during the call (NX-19).
    unsafe { read(area, offset, bytes.as_mut_ptr(), bytes.len()) == 0 }
}

/// `write`: whether the host kept `bytes` in `area` at `offset`.
pub(crate) fn write_area(area: u32, offset: u32, bytes: &[u8]) -> bool {
    // SAFETY: the host reads only the slice's bytes, during the call (NX-19).
    unsafe { write(area, offset, bytes.as_ptr(), bytes.len()) == 0 }
}

/// `random`.
pub(crate) fn fill_random(bytes: &mut [u8]) {
    // SAFETY: the host writes only the slice's bytes, during the call (NX-19).
    unsafe { random(bytes.as_mut_ptr(), bytes.len()) };
}

/// `bind`: the first slot of the module's entries, or 0.
pub(crate) fn bind_module(
    code: &[u8],
    data: usize,
    stack: usize,
    slots: u32,
    alignment: u32,
    count: u32,
) -> u32 {
    // SAFETY: the host reads only the module's bytes, during the call, and instantiates the module
    // with its data at `data` and its stack below `stack`, inside the memory that `code::Code` keeps
    // for them (NX-18, NX-19).
    unsafe {
        bind(
            code.as_ptr(),
            code.len(),
            data,
            stack,
            slots,
            alignment,
            count,
        )
    }
}

/// `unbind`.
pub(crate) fn unbind_module(first: u32) {
    unbind(first);
}

/// `reset`.
pub(crate) fn request_reset() {
    reset();
}

/// `diagnostic`.
pub(crate) fn log(text: &str) {
    // SAFETY: the host reads only the slice's bytes, during the call (NX-19).
    unsafe { diagnostic(text.as_ptr(), text.len()) };
}

/// The entry in table slot `slot`, which `bind` filled with an export of type `(i32) -> i32`.
///
/// On WebAssembly a function pointer is the index of its slot in the instance's function table, so
/// the slot is the entry's address. The caller keeps the module bound for as long as the entry is
/// called (`code::Code` unbinds it only when it is dropped with its program).
pub(crate) fn table_entry(slot: u32) -> Entry {
    // SAFETY: `bind` installed in `slot` an export that NX-18's checks found to be a function of
    // type `(i32) -> i32`, the signature of every entry (specification 44 §5.4), and the slot
    // stays installed until the module is unbound, after its program and every copy of the entry
    // are dropped.
    unsafe { Entry::from_address(core::ptr::without_provenance(slot as usize)) }
}

/// [`table_entry`] for an entry of library code (specification 44 §5.4, kinds 10 to 12).
pub(crate) fn library_table_entry(slot: u32) -> LibEntry {
    // SAFETY: as for `table_entry`: an entry of library code has the same type, `(i32) -> i32`
    // (specification 44 NX-25).
    unsafe { LibEntry::from_address(core::ptr::without_provenance(slot as usize)) }
}

/// `trust_interface_version`.
#[unsafe(no_mangle)]
pub extern "C" fn trust_interface_version() -> u32 {
    crate::interface::INTERFACE_VERSION
}

/// `trust_boot`.
#[unsafe(no_mangle)]
pub extern "C" fn trust_boot(id: u64, boot: u32, cause: u32, program: u32, checkpoint: u32) -> i32 {
    crate::runtime::boot(id, boot, cause, program, checkpoint)
}

/// `trust_simulation`.
#[unsafe(no_mangle)]
pub extern "C" fn trust_simulation(speed: u32) -> i32 {
    crate::runtime::simulation(speed)
}

/// `trust_poll`.
#[unsafe(no_mangle)]
pub extern "C" fn trust_poll() -> i32 {
    crate::runtime::poll()
}

/// `trust_resource_state`.
#[unsafe(no_mangle)]
pub extern "C" fn trust_resource_state() -> u32 {
    crate::runtime::resource_state()
}
