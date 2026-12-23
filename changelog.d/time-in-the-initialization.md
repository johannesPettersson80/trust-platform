### Fixed

- `TIME()` in `FB_init` and in the rest of a restart's initialization is the time that the program goes on
  with. It was zero at every restart, so that a block which kept the time of its start found, at the first
  scan after a restart, that all the time since the runtime started had passed (specification 10 §4.8).
- A cold or warm restart keeps a block's `noinit` members in every array element, including blocks
  inside structures and nested arrays.
- `trust-runtime bench init` and `bench project` use the project's `vendor_profile` as `build` does.
  They used IEC rules even for CODESYS projects, skipping `FB_init` or refusing valid code.
