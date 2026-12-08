### Fixed

- `trust-dev test --device`, `trust-dev rust bench --device` and the conformance suite's device runs install
  programs with an event store of 16 events, so an ESP32-C6 with Wi-Fi accepts test programs over about 4.7
  KB.
