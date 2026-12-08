### Fixed

- A runtime whose heap has no room for a reply's text answers `no room for a reply longer than <n> bytes`
  instead of aborting; on an ESP32-C6 with Wi-Fi, a `status` after a large install or an online change could
  reset the chip.
