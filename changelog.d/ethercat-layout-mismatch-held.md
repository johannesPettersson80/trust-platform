### Fixed

- EtherCAT: a chain whose process image differs in size from the configured chain's now refuses every
  read and write until the runtime starts the program again. Before, only the first exchange was
  refused: the fault that it raised wrote the safe state onto the mismatched chain, in the wrong
  layout, and a restart that kept the driver exchanged on it.
- EtherCAT: under `on_error = "warn"` or `"ignore"`, a failed read or write now degrades the driver
  until the next read or write of its kind completes. Before, one failed write left the driver
  degraded and every later safe state unconfirmed until the driver was built again.
