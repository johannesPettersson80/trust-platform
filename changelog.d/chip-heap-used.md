### Fixed

- An ESP32-C6's `capabilities` counts the heap's used bytes over its data regions only. Counting the program
  region too made the used bytes approach the capacity while the data heap had room.
