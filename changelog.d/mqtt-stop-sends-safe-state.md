### Fixed

- A runtime that ends its process after a deliberate stop, such as `trust-runtime ctl shutdown --exit` or a
  termination signal, now sends its MQTT safe state before it exits. The `mqtt` driver confirmed the safe state once
  the publish was handed to its worker, and the process could end before the worker sent it, so the broker never
  received it. Dropping the driver now waits, at most 200 ms as on a chip, for the worker to send what waits, the
  safe state among it, then DISCONNECT, and to close the connection; without a running session it returns at once.
