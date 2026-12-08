### Added

- The runtime warns at every start when two composed I/O drivers fill the same input bytes, where the later
  one overwrites the earlier at every cycle: it logs `io_inputs_overlap` with both links and the shared bytes.
  Such a composition still runs.
- The analog, counter, CAN and loopback drivers declare the input bytes they fill, as the other drivers do, so
  a value located there is marked stale while their link exchanges no data, and the overlap warning names
  them.
