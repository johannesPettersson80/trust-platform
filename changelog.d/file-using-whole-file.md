### Fixed

- A `USING` directive after a declaration applies to that declaration too in the file's own checks, as it
  already did in the compiled program. A structure's base written before it could not be resolved, and a
  variable of a type named like a standard block, such as `TON`, was checked as the standard block.
