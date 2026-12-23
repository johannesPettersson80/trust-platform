### Fixed

- A Rust POU that uses a table of texts or of functions, a `&dyn` value or `write!` is refused with its
  name and place and with what to write instead. The refusal said "the module has writable data in .data"
  or that a `static` with a name of the compiler's own changes, and named nobody (specification 48 RU-13).
- A Rust POU with a `match` that chooses between texts builds for every device. The compiler could make a
  table of the texts' addresses of it, which the build refused, on an ESP32-C6 for one.
- **Rust POU names.** A build error about a possible panic in `read_table` no longer blames
  another function called `read`.
