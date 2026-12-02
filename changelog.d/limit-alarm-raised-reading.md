### Fixed

- The alarm list's value against the limit is now the reading of the scan in which the alarm came in. A limit alarm
  that runs in a faster task than the one calling `Hmi.Display` showed the value as the display read it, up to one
  display cycle later: the tank example's high-high alarm, which trips the inlet pump, showed "2.786 < 2.800" because
  the level had already fallen. `Alarm.LimitAlarm` now latches its `Value` and `Limit` in the new outputs
  `RaisedValue` and `RaisedLimit` when it becomes active, and the display shows those.
