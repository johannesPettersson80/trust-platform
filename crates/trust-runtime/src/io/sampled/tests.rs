//! Specification 11 §6.5 and 42 §5.4. Use the same registry as the host.
use crate::io::{IoDriver, IoDriverRegistry};
use crate::value::Duration;

fn driver(name: &str, text: &str) -> Box<dyn IoDriver> {
    let registry = IoDriverRegistry::default_registry();
    let params = toml::from_str(text).unwrap();
    let driver = registry.build(name, &params).unwrap().unwrap().driver;
    assert!(driver.is_simulated());
    for len in [0, 1, 3, 512] {
        assert_eq!(
            registry.declared_inputs(name, &params, len).unwrap(),
            driver.input_bytes_with_outputs(len),
            "validate and the running driver disagree at {len} bytes"
        );
    }
    driver
}

fn sample(d: &mut dyn IoDriver, ms: i64) -> [u8; 3] {
    let mut image = [0xff, 0xf0, 0x5a];
    d.read_inputs_at(&mut image, Duration::from_millis(ms))
        .unwrap();
    image
}

#[test]
fn generated_low_bits_do_not_clobber_neighbours_or_count_polls() {
    let mut d = driver(
        "simulated",
        "input_count = 10\nmode = 'counter'\nscan_period_ms = 25",
    );
    let d = d.as_mut();
    assert_eq!(d.input_bytes(), vec![0..2]);
    // Sample zero is relative to the first read, even at nonzero PLC time.
    assert_eq!(sample(d, 17), [0, 0xf0, 0x5a]);
    assert_eq!(sample(d, 41), [0, 0xf0, 0x5a]);
    assert_eq!(sample(d, 43), [1, 0xf0, 0x5a]);
    assert_eq!(sample(d, 43), [1, 0xf0, 0x5a]);
    assert_eq!(sample(d, 67), [2, 0xf0, 0x5a]);
    assert_eq!(sample(d, 17 + 25 * 769), [1, 0xf3, 0x5a]);
    assert_eq!(sample(d, 17 + 25 * 1024), [0, 0xf0, 0x5a]);
    assert_eq!(sample(d, 9), [0, 0xf0, 0x5a]);
    assert_eq!(sample(d, 34), [1, 0xf0, 0x5a]);
}

#[test]
fn random_sample_depends_only_on_elapsed_periods() {
    let mut d = driver("simulated", "mode='random'\ninput_count=13");
    let first = sample(d.as_mut(), 0);
    assert_eq!(sample(d.as_mut(), 9), first);
    assert_eq!(first[1] & 0xe0, 0xe0);
    assert_eq!(first[2], 0x5a);
    let next = sample(d.as_mut(), 10);
    assert_ne!(first, next, "the driver still ignores random mode");
    let mut repeated = driver("sim", "mode='random'\ninput_count=13");
    assert_eq!(sample(repeated.as_mut(), 25), first);
    assert_eq!(sample(repeated.as_mut(), 35), next);
    assert_eq!(sample(d.as_mut(), 0), first);
}

#[test]
fn hold_last_at_25ms_samples_only_at_boundaries_and_accepts_safe_outputs() {
    let mut d = driver(
        "loopback",
        "input_count=15\noutput_count=4\nmode='hold_last'\nscan_period_ms=25",
    );
    let d = d.as_mut();
    assert_eq!(d.input_bytes_with_outputs(2), vec![0..1]);
    d.write_outputs(&[0x35, 0x02]).unwrap();
    assert_eq!(sample(d, 0), [0xf5, 0xf0, 0x5a]);
    d.write_outputs(&[0x3c, 0x03]).unwrap();
    assert_eq!(sample(d, 24), [0xf5, 0xf0, 0x5a]);
    let mut probe = [0];
    d.read_inputs(&mut probe).unwrap();
    assert_eq!(probe, [5]);
    assert_eq!(sample(d, 25), [0xfc, 0xf0, 0x5a]);
    d.write_safe_outputs(&[0]).unwrap();
    assert_eq!(sample(d, 26), [0xf0, 0xf0, 0x5a]);
    d.write_outputs(&[0x38]).unwrap();
    assert_eq!(sample(d, 49), [0xf0, 0xf0, 0x5a]);
    assert_eq!(sample(d, 50), [0xf8, 0xf0, 0x5a]);
}

#[test]
fn widths_and_defaults_preserve_unowned_inputs() {
    let original = [0xff, 0xf0, 0x5a];
    for (name, settings) in [
        ("simulated", ""),
        ("noop", ""),
        ("simulated", "mode='counter'\ninput_count=0"),
        ("loopback", "output_count=0"),
        ("loopback", "input_count=0"),
    ] {
        let mut d = driver(name, settings);
        d.write_outputs(&[0; 4]).unwrap();
        assert_eq!(sample(d.as_mut(), 10), original);
        assert!(d.input_bytes_with_outputs(4).is_empty());
    }
    let mut mirror = driver("loopback", "input_count=9");
    mirror.write_outputs(&[5, 0xff, 0xff]).unwrap();
    assert_eq!(sample(mirror.as_mut(), 0), [5, 0xf1, 0x5a]);
    mirror.write_outputs(&[4, 0]).unwrap();
    assert_eq!(sample(mirror.as_mut(), 1), [4, 0xf0, 0x5a]);
    let mut old = driver("loopback", "");
    old.write_outputs(&[1, 2, 3, 4]).unwrap();
    assert_eq!(sample(old.as_mut(), 0), [1, 2, 3]);
}

#[test]
fn modes_accepted_by_the_form_also_open_in_the_runtime() {
    // Specification 11 §6.5. The form trims the chosen name. Parsing the
    // original TOML literally used to reject the same value at startup.
    let mut counter = driver("simulated", "mode = ' counter '");
    assert_eq!(sample(counter.as_mut(), 0)[0], 0);
    assert_eq!(sample(counter.as_mut(), 10)[0], 1);
    let mut held = driver("loopback", "mode = ' hold_last '");
    held.write_outputs(&[4]).unwrap();
    assert_eq!(sample(held.as_mut(), 0)[0], 4);
    held.write_outputs(&[6]).unwrap();
    assert_eq!(sample(held.as_mut(), 9)[0], 4);
    assert_eq!(sample(held.as_mut(), 10)[0], 6);
}

#[test]
fn reject_invalid_parameters_before_opening_a_driver() {
    let registry = IoDriverRegistry::default_registry();
    for (name, mode) in [("loopback", "counter"), ("simulated", "mirror")] {
        for text in [
            "input_count=-1",
            "output_count=4097",
            "scan_period_ms=0",
            "scan_period_ms=60001",
            "scan_period_ms=1.5",
            "input_count='8'",
            "unexpected=true",
            &format!("mode='{mode}'"),
        ] {
            let params = toml::from_str(text).unwrap();
            assert!(registry.validate(name, &params).is_err(), "{name} {text}");
            assert!(registry.build(name, &params).is_err());
        }
        registry
            .validate(
                name,
                &toml::from_str("input_count=4096\noutput_count=0\nscan_period_ms=60000").unwrap(),
            )
            .unwrap();
    }
}
