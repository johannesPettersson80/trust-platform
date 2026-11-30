### Fixed

- `trust-runtime ctl`, the `trust-runtime ui` console and trust-dev's requests report a runtime that does not answer
  within the wait as `no response from <endpoint> within 750 ms`, as a chip's serial port already did, instead of the
  operating system's `Resource temporarily unavailable (os error 11)` on Linux and macOS (specification 11, 6.8.1).
