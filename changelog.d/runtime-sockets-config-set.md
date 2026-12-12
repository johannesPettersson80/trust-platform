### Added

- An Admin can change `[runtime.sockets]`, what the program's socket blocks may reach, while the
  program runs: `ctl config-set sockets.connect` or `sockets.listen` with the whole list. Each
  block's next attempt reads the new list, an open connection stays open, and `config-get` shows
  the lists in use (specification 49 §3 item 5).
