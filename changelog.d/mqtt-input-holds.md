### Fixed

- An MQTT input keeps its last message's value while the broker is connected, as a PLC's MQTT client does. A
  scan without a new message counted as stale, so under the default `on_error = "fault"` a topic that
  publishes on change faulted the runtime at its first scan.

### Added

- `stale_after_ms` for the MQTT driver (0, no limit, by default): an input whose last message is older is
  stale, for a topic that publishes cyclically, such as a heartbeat.
