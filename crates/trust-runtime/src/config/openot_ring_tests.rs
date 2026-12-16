//! The size of the OpenOT ring, `[runtime.openot] capacity` (specification 27 §12.4): 1 to
//! 4,294,967,295 bytes, the most that the ring's header records in its four bytes. Reading
//! `runtime.toml` refuses any other size, so that `trust-runtime validate` and `check` refuse it as
//! the start does.

use super::parser::parse_runtime_toml_from_text;
use super::tests::runtime_toml;

fn openot_ring_of(capacity: &str) -> String {
    format!(
        "{}\n[runtime.openot]\nenabled = true\npath = \"openot.shm\"\ncapacity = {capacity}\n",
        runtime_toml()
    )
}

/// The smallest size, 1 byte, and the most that the ring's header records, 4,294,967,295 bytes, are
/// read as given. Wrong behaviour caught: a limit below the header's, which refuses a ring that the
/// runtime can run.
#[test]
fn every_ring_size_from_one_byte_to_the_most_its_header_records_is_read() {
    for (text, capacity) in [("1", 1_usize), ("4294967295", 4_294_967_295)] {
        let runtime = parse_runtime_toml_from_text(&openot_ring_of(text), "runtime.toml")
            .unwrap_or_else(|error| panic!("a ring of {text} bytes: {error}"));
        assert_eq!(runtime.openot.capacity, capacity);
    }
}

/// A ring of 4,294,967,296 bytes, one more than its header records, is refused when the file is
/// read, with `runtime.openot.capacity must be <= 4294967295`. Wrong behaviour caught: a ring larger
/// than its header records, which `validate` reported as ok and which every reader of the ring then
/// refused. (On a 32-bit target no `usize` holds the size, and reading refuses it as such.)
#[cfg(target_pointer_width = "64")]
#[test]
fn a_ring_larger_than_its_header_records_is_refused_when_the_file_is_read() {
    let error = parse_runtime_toml_from_text(&openot_ring_of("4294967296"), "runtime.toml")
        .expect_err("a ring of 4294967296 bytes");
    assert!(
        error
            .to_string()
            .contains("runtime.openot.capacity must be <= 4294967295"),
        "{error}"
    );
}
