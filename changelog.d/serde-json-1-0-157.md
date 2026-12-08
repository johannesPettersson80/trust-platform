### Security

- `serde_json` is 1.0.157 in every lock and manifest, for RUSTSEC-2026-0649 and RUSTSEC-2026-0650: with
  `raw_value`, which the runtime builds, a crafted JSON input could overflow the stack past the nesting limit
  and end the process, and the runtime parses some request bodies, an HMI deployment's among them, into a
  `Value`; a `RawValue` read from a map could also hold more than one JSON value. A test keeps every lock at
  1.0.157 or later.
