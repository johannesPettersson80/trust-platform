### Fixed

- `io.toml` now refuses a `[[io.safe_state]]` entry whose address is no output: an input (`%I`), a
  memory address (`%M`) or a wildcard (`%Q*`). Before, such an entry loaded, so a typo such as
  `%IX0.0` for `%QX0.0` left the intended output at its last value on a stop or a fault.
  `trust-runtime validate`, the start, a deployment and every save of `io.toml` name the entry and
  its address.
