### Fixed

- A Rust POU that uses a table of texts or of functions, a `&dyn` value or `write!` is refused with its
  name and place and with what to write instead. The refusal said "the module has writable data in .data"
  or that a `static` with a name of the compiler's own changes, and named nobody (specification 48 RU-13).
