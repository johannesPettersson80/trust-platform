//! The size of the OpenOT ring in the Devices & Connections form: `[runtime.openot] capacity`,
//! which `runtime.toml`'s description gives as the size of the ring in bytes, at least 1.

use serde_json::json;

use super::{errors_contain_field, protocols};
use crate::control::comm_handlers::apply::validate_runtime_file_fields_for_contract;

/// The form names the ring's size in bytes, and its help says that the newest records take the
/// place of the oldest when the ring is full. Wrong behaviour caught: the field named a count of
/// records kept, as the event store's capacity is, so a user sized a byte ring in records.
#[test]
fn the_openot_form_gives_the_size_of_the_ring_in_bytes() {
    let openot = protocols()
        .into_iter()
        .find(|protocol| protocol.id == "openot")
        .expect("the OpenOT form");
    let capacity = openot
        .fields
        .iter()
        .find(|field| field.id == "capacity")
        .expect("the ring's size");
    assert_eq!(capacity.label, "Size of the file (bytes)");
    assert_eq!(
        capacity.help,
        "The size of the shared-memory ring, in bytes. When it is full, the newest records take \
         the place of the oldest."
    );
    assert_eq!(
        capacity.validation,
        Some(json!({ "kind": "integer_range", "min": 1, "max": 4_294_967_295_i64 }))
    );
}

/// The form takes every ring size from 1 byte to 4,294,967,295 bytes, the most that the ring's
/// header records: 2,000,000 bytes, which `runtime.toml` accepts, is accepted, and 0 and
/// 4,294,967,296 are refused. Wrong behaviour caught: the event store's limit of 1,000,000 kept as
/// the ring's, which refused a 2 MB ring that the runtime starts with.
#[test]
fn the_openot_form_takes_every_ring_size_that_the_ring_records() {
    for (capacity, refused) in [
        (1, false),
        (2_000_000, false),
        (4_294_967_295, false),
        (0, true),
        (4_294_967_296, true),
    ] {
        let mut params = toml::map::Map::new();
        params.insert("path".into(), toml::Value::String("openot.shm".into()));
        params.insert("capacity".into(), toml::Value::Integer(capacity));
        let errors = validate_runtime_file_fields_for_contract("openot", &params);
        assert_eq!(
            errors_contain_field(&errors, "capacity"),
            refused,
            "capacity {capacity}: {errors:?}"
        );
    }
}
