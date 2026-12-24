### Fixed

- **MQTT messages in the same scan.** A bad temperature could make the driver lose a stop
  command that arrived in the same scan. Each message now counts separately. A value that
  does not convert leaves its input unchanged and appears in the driver's health. With
  `on_error = "warn"` or `"ignore"`, the program gets the good values in the same scan.
  With `on_error = "fault"`, it gets them on the next successful read.
- **MQTT commands before a disconnect.** The driver keeps whole messages such as a stop command
  even when the broker closes the connection before the next scan.
