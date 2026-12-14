### Fixed

- Compile (`trust-runtime check`) now reads `simulation.toml` as the runtime reads it when it
  starts, so a project whose simulation the runtime refuses fails Compile with the code
  `config.simulation`, instead of passing it and failing at Start. Such projects include a plant
  whose command source is neither an address nor a variable's path, such as `Main.Levels[1]`, a
  model given another number of signals than it takes, or a feedback target that two plants write.
- While `simulation.toml` is open, VS Code now shows what the runtime refuses in it as an error, in
  the runtime's own words, and updates it as you type, as it already did for `runtime.toml`,
  `io.toml`, `ads.toml` and `opcua_client.toml`. A refused text in a list, such as a plant's command
  source, is marked where it is written.
- A `seed` of `-1` or `1.5` in `simulation.toml` is now refused with `simulation.seed must be an
  integer from 0 to 18446744073709551615 or 'random'`, rather than a message that named a Rust type.
