### Fixed

- OSCAT example `dairy_separator_adapter_state` reads a drive's running at bit 2 of its status word, not bit
  10, runs the drive through a new output (`%QX0.3`), cleans only at full speed with the feed closed, stops
  with the start command, and holds a fault until a reset (`%IX0.4`). It could never leave its fault state,
  nor get past spin-up.
