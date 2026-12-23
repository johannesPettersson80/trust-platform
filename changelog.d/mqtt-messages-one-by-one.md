### Fixed

- One MQTT message whose value did not convert (a text that is no number, `NaN`, a value too large for its type) made the scan drop every other message that had arrived since the scan before, also those of other topics: a stop command that came together with a bad temperature was lost, and the broker never sent it again. Each message now counts for itself. The bad one changes nothing and is named in the driver's health; the others reach the program, with `on_error = "warn"` or `"ignore"` in the same scan, and with `"fault"` in the first scan after the fault is cleared.
