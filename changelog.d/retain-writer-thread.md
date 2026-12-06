### Changed

- A computer's runtime writes a due save of the retained values on a thread of its own, so a scan
  no longer waits for the storage. On a Raspberry Pi 5's NVMe drive each save held its scan for
  about 13 ms, and up to 30 ms, more than a fast task's cycle. The scan captures the values as
  before. A failed write now fails the next scan before its outputs, as on a board, and a stop
  still writes the newest values before the runtime reports Stopped (specification 11 §6.7).
