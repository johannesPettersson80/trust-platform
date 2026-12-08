### Fixed

- The alarm list's value against the limit is the reading of the scan in which the alarm came in:
  `Alarm.LimitAlarm` latches the new outputs `RaisedValue` and `RaisedLimit`. An alarm in a faster task than
  `Hmi.Display` showed a later reading, such as "2.786 < 2.800".
