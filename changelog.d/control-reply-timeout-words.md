### Fixed

- `trust-runtime ctl`, the `trust-runtime ui` console and trust-dev report a runtime that does not answer in
  time as `no response from <endpoint> within 750 ms`, as a chip's serial port already did, instead of
  `Resource temporarily unavailable (os error 11)` or a message without the endpoint.
