struct Message([u8; 160], usize);
impl core::fmt::Write for Message {
    fn write_str(&mut self, text: &str) -> core::fmt::Result {
        let Some(to) = self.0.get_mut(self.1..self.1 + text.len()) else {
            return Err(core::fmt::Error);
        };
        to.copy_from_slice(text.as_bytes());
        self.1 += text.len();
        Ok(())
    }
}

fn report(code: i32) {
    use core::fmt::Write;
    if code == 0 {
        return;
    }
    let mut message = Message([0; 160], 0);
    {
        let state = INSTANCE.0.borrow();
        let _ = write!(
            message,
            "truST fault {code}, task {}, entry {}, statement {}",
            state.task, state.entry, state.stmt
        );
    }
    let translated = match code {
        1 => 1,
        4 => 2,
        n if n > 0 => 1000 + n as u32,
        _ => 1000,
    };
    report_fault(translated, &message.0[..message.1])
}

#[unsafe(no_mangle)]
pub extern "C" fn trust_data() -> u32 {
    INSTANCE.0.as_ptr() as u32
}

#[unsafe(no_mangle)]
pub extern "C" fn oip_interface() -> u32 {
    1
}
#[unsafe(no_mangle)]
pub extern "C" fn oip_init() {
    report(access(Controller::init));
}
#[unsafe(no_mangle)]
pub extern "C" fn oip_run_task(index: u32) {
    let now = now_ns();
    report(access(|state| {
        if index as usize >= TASKS.len() {
            return -2;
        }
        let code = state.begin(now);
        if code != 0 {
            return code;
        }
        let code = state.run(index);
        if code != 0 {
            return code;
        }
        state.end()
    }));
}
