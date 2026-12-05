### Changed

- A chip that trusts signing keys verifies an online change's post-quantum (SLH-DSA) signature a
  step at a time between scans, once it has hashed the uploaded program, so an online change to a
  program signed with Ed25519 and SLH-DSA together does not stall the running program for the whole
  verification. It answers other requests once that work is done. On an ESP32-C6 running a 10 ms
  task, such a change costs the task 3 of its cycles, those of the Ed25519 check at the change.

### Fixed

- A chip that trusts signing keys no longer stops answering after an online change's upload when its
  program's scans leave less time than one step of the work on the program's signature: it now takes
  one step after each scan until the work is done.
