### Fixed

- After a stop or a fault, a `can` driver on Linux sends the `[[io.safe_state]]` values in a frame of
  every transmit at once and keeps sending them at each transmit's `period_ms` while the runtime
  stays stopped or faulted (specification 11 §6.5). Before, only the transmits due at that moment
  carried the safe values, once; a receiver without a timeout of its own kept the last running
  values, while the stop reported the safe state as confirmed.
- A frame that the CAN interface does not take is sent again at the `can` driver's next exchange
  instead of a whole period later, and its failure stays in the driver's health until it goes out;
  before, the health showed healthy at the next exchange while the frame was still missing
  (specification 11 §6.5).
