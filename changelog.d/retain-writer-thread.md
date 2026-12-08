### Changed

- A computer's runtime writes retained values on a thread of its own, so a scan no longer waits for storage
  (about 13 ms, up to 30 ms, on a Raspberry Pi 5's NVMe). A failed write fails the next scan, as on a board,
  and a stop still writes the newest values first.
