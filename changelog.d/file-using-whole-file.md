### Fixed

- A `USING` directive that a file holds after a declaration applies to that declaration too in the
  file's own checks, as it already did in the compiled program and where another file used one of
  the file's types. A structure's base written before the directive could not be resolved, and a
  variable of a type named like a standard block, such as `TON`, written before it was checked as
  the standard block while the program was built with the block that the directive brings in
  (specification 04 §9, rule 2; docs/IEC_DECISIONS.md, 2026-12-06).
