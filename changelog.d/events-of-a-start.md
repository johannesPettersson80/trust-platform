### Fixed

- `ctl events` and the log of `trust-runtime run` and `play` show what the program's start recorded:
  the retained values that a warm start dropped or migrated, and the `connected` event of an
  EtherNet/IP connection that opened before the first scan. Before, those events were lost.
