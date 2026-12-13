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

impl Controller {
    // OIP writes forces to the public cells before each scan. Handle those
    // external writes separately from sampling the input and marker bindings.
    fn apply_overrides(&mut self) -> i32 {
        // Every wire TIME is an unsigned u32 count of milliseconds. Check all
        // the wider cells before copying any part of the new image.
        if OIP_TIMES
            .iter()
            .any(|&(_, _, at)| self.data[at + 4..at + 8] != [0; 4])
        {
            self.code = FaultCode::Overflow as u32;
            return self.code as i32;
        }
        for &(wire, previous, at) in OIP_TIMES {
            // A raw alias can change the wire directly between scans.
            if self.data[at..at + 4] != self.data[previous..previous + 4] {
                self.data.copy_within(at..at + 4, wire);
            }
        }
        let (start, length) = AREAS[1];
        for binding in OUTPUTS {
            if binding.image != trust_plc_abi::AREA_OUTPUTS {
                continue;
            }
            let wire = binding.byte as usize;
            let public = IMAGES[1] + (wire - start);
            let variable = binding.variable as usize;
            let width = binding.width as usize;
            if width == 0 {
                let bit = binding.bit;
                if (self.data[public] ^ self.data[wire]) & (1 << bit) != 0 {
                    self.data[variable] = (self.data[public] >> bit) & 1;
                }
            } else if self.data[public..public + width] != self.data[wire..wire + width] {
                // An unchanged TIME still has its sub-millisecond remainder
                // in the program, even though its wire image has been rounded.
                if binding.millis {
                    let mut bytes = [0; 4];
                    bytes.copy_from_slice(&self.data[public..public + 4]);
                    let nanos = i64::from(u32::from_le_bytes(bytes)) * 1_000_000;
                    self.data[variable..variable + 8].copy_from_slice(&nanos.to_le_bytes());
                } else {
                    self.data.copy_within(public..public + width, variable);
                }
            }
        }
        self.data
            .copy_within(IMAGES[1]..IMAGES[1] + length as usize, start);
        0
    }

    fn expose_times(&mut self, code: i32) -> i32 {
        if code == 0 {
            for &(wire, _, at) in OIP_TIMES {
                self.data.copy_within(wire..wire + 4, at);
                self.data[at + 4..at + 8].fill(0);
            }
        }
        code
    }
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
    report(access(|state| {
        let code = state.init();
        state.expose_times(code)
    }));
}
#[unsafe(no_mangle)]
pub extern "C" fn oip_run_task(index: u32) {
    let now = now_ns();
    report(access(|state| {
        if index as usize >= TASKS.len() {
            return -2;
        }
        if !state.initialized || state.open || now < state.now {
            return -1;
        }
        let code = state.apply_overrides();
        if code != 0 {
            return code;
        }
        let code = state.begin(now);
        if code != 0 {
            return code;
        }
        let code = state.run(index);
        if code != 0 {
            return code;
        }
        let code = state.end();
        state.expose_times(code)
    }));
}
