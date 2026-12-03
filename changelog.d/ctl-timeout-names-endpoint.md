### Fixed

- When a runtime on this computer did not answer in time, `trust-runtime ctl`, the `trust-runtime ui` console and the
  requests of `trust-dev` reported `no response within 750 ms` without saying which runtime. They now name its
  endpoint, as specification 11 states and as a connection to a board already did:
  `no response from tcp://127.0.0.1:5500 within 750 ms`.
