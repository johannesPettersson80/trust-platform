# Siemens engineering library

The full host collects the facts described by [specification 53](../../docs/specs/53-siemens-scl-target.md).
The product command reads the source project without generating blocks.
For an offline code review, use a matching build of the host and example.

```sh
trust-runtime siemens plan --project examples/siemens_scl_v1 --json > preview.json
cargo run --locked -p trust-tia --example inspect_source < preview.json
```

The example writes an **unqualified draft** to stdout. Only use a fresh preview
of a project you reviewed. This tool cannot authenticate a saved preview or
establish Siemens compatibility. The documents include proposed external
sources and a caller fragment. The fragment has no OB number or hardware
configuration. Tags describe proposed connections. Inventory, access mode,
encoding, restart, transfer boundaries and compilation all need independent
V18 evidence. Keep the results outside the source tree.

No TIA project, simulator, runtime image or device is opened or changed.
