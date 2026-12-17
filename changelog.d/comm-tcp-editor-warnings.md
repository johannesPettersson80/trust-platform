### Added

- The editor shows the socket warning of `trust-runtime build` at the block's call while the
  program is written: when the project's `runtime.toml`, as it is saved, does not allow the address
  that a socket block's call gives as literals, the call is marked with the sentence `ctl diagnose`
  gives for that refusal and the entry to add. The open sources are checked again when
  `runtime.toml` changes on disk (specification 49 §8 item 5).
