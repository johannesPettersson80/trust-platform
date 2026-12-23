### Fixed

- `TIME()` in `FB_init` and in the rest of a restart's initialization is the time that the program goes on
  with. It was zero at every restart, so that a block which kept the time of its start found, at the first
  scan after a restart, that all the time since the runtime started had passed (specification 10 §4.8).
