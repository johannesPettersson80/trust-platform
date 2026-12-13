// The only foreign calls of OIP interface 1. No borrow of the controller spans either call.
#[link(wasm_import_module = "oip")]
unsafe extern "C" {
    safe fn now_ns() -> i64;
    fn fault(code: u32, text: *const u8, length: u32);
}

fn report_fault(code: u32, message: &[u8]) -> ! {
    // SAFETY: the import reads the live, bounded UTF-8 bytes synchronously from this
    // instance's 32-bit memory. A returning host still cannot continue the failed scan.
    unsafe { fault(code, message.as_ptr(), message.len() as u32) };
    core::arch::wasm32::unreachable()
}
