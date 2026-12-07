### Security

- `serde_json` is 1.0.157 in every lock of the repository, and every manifest that names its version requires 1.0.157,
  for RUSTSEC-2026-0649 and RUSTSEC-2026-0650. With its `raw_value` feature, which the runtime builds through
  `trust-runtime-services`, a crafted JSON input could overflow the stack of serde_json 1.0.152 while it parsed a
  `Value`, past its nesting limit of 128, which ends the process; the runtime parses some requests into a `Value`, an
  HMI deployment's body among them. A `RawValue` deserialized from a map could also hold more than one JSON value. A
  test keeps every lock at 1.0.157 or later.
