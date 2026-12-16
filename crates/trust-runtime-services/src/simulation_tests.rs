//! Specification 46, §6.1 item 5: the I/O drivers that touch no real I/O. Each name is written out by hand.

use super::is_nonphysical_driver;

#[test]
fn the_five_named_drivers_touch_no_real_io() {
    for name in ["simulated", "sim", "noop", "loopback", "none"] {
        assert!(is_nonphysical_driver(name), "{name} touches no real I/O");
    }
}

#[test]
fn any_other_driver_makes_the_target_physical() {
    // A rule that matched a prefix or a part of the name would call "simulator" or "loopback-tcp" simulated.
    for name in [
        "modbus-tcp",
        "gpio",
        "ethercat",
        "simulator",
        "loopback-tcp",
    ] {
        assert!(!is_nonphysical_driver(name), "{name} is physical");
    }
}
