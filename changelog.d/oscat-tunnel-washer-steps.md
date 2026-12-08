### Fixed

- OSCAT example `tunnel_washer_chain` can release a clean batch, decides each batch once on a new `BatchDone`
  input (`%IX0.1`), reads the rinse conductivity from `%IW6`, and drives `ReleaseOut`, `RinseOut` and
  `HoldOut` (`%QX0.2` to `%QX0.4`). It rejected every batch that nobody attended.
