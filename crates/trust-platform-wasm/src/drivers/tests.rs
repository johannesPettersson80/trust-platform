//! Specification 44 NX-17: the host's process image takes the place of the drivers that touch no
//! real I/O, and a record that enables any other is refused with the chips' text.

use trust_runtime_core::deployment::IoDriver;

use super::check;

fn driver(name: &str, enabled: bool) -> IoDriver {
    IoDriver {
        name: name.into(),
        enabled,
        inputs: Vec::new(),
        outputs: Vec::new(),
        params: None,
    }
}

#[test]
fn the_hosts_image_takes_the_place_of_the_simulated_drivers_only() {
    // Catches a `modbus-tcp` driver accepted and then silently not run, so the program would wait
    // for a device it never reaches; a `loopback` driver accepted although no output reaches the
    // inputs; and a disabled driver refused, which the project does not run anywhere.
    assert_eq!(check(&[]), Ok(()));
    assert_eq!(
        check(&[
            driver("simulated", true),
            driver(" SIM ", true),
            driver("none", true)
        ]),
        Ok(())
    );
    assert_eq!(check(&[driver("modbus-tcp", false)]), Ok(()));
    assert_eq!(
        check(&[driver("simulated", true), driver("modbus-tcp", true)]),
        Err(String::from(
            "the installed application uses the modbus-tcp driver, which the WebAssembly host \
             does not carry out"
        ))
    );
    assert_eq!(
        check(&[driver("loopback", true)]),
        Err(String::from(
            "the installed application uses the loopback driver, which the WebAssembly host does \
             not carry out"
        ))
    );
}
