### Changed

- A chip that trusts signing keys verifies an online change's SLH-DSA signature a step at a time between
  scans, so the change does not stall the running program; on an ESP32-C6 with a 10 ms task it costs 3 cycles.

### Fixed

- Such a chip no longer stops answering after an online change's upload when the scans leave less time than
  one verification step.
