#[unsafe(no_mangle)]
pub extern "C" fn trust_data() -> u32 {
    INSTANCE.0.as_ptr() as u32
}

#[unsafe(no_mangle)]
pub extern "C" fn trust_interface() -> u32 {
    1
}
#[unsafe(no_mangle)]
pub extern "C" fn trust_init() -> i32 {
    access(Controller::init)
}
#[unsafe(no_mangle)]
pub extern "C" fn trust_begin(now_ns: i64) -> i32 {
    access(|state| state.begin(now_ns))
}
#[unsafe(no_mangle)]
pub extern "C" fn trust_run_task(index: u32) -> i32 {
    access(|state| state.run(index))
}
#[unsafe(no_mangle)]
pub extern "C" fn trust_end() -> i32 {
    access(Controller::end)
}
#[unsafe(no_mangle)]
pub extern "C" fn trust_fault_code() -> u32 {
    INSTANCE.0.borrow().code
}
#[unsafe(no_mangle)]
pub extern "C" fn trust_fault_stmt() -> u32 {
    INSTANCE.0.borrow().stmt
}
#[unsafe(no_mangle)]
pub extern "C" fn trust_fault_task() -> u32 {
    INSTANCE.0.borrow().task
}
#[unsafe(no_mangle)]
pub extern "C" fn trust_fault_entry() -> u32 {
    INSTANCE.0.borrow().entry
}
