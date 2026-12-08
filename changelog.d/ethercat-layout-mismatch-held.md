### Fixed

- EtherCAT: a chain whose process image differs in size from the configured one refuses every read and write
  until the program starts again. Only the first exchange was refused, and the safe state was then written in
  the wrong layout.
- EtherCAT: under `on_error = "warn"` or `"ignore"`, a failed read or write degrades the driver only until the
  next exchange of its kind completes.
