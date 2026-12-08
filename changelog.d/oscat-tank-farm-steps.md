### Fixed

- OSCAT example `tank_farm_transfer_skid` measures its tanks: a high alarm above 90 % clears below 85 %, an
  alarm stays unacknowledged until acknowledged, an acknowledgement never clears an active alarm, and an area
  stop holds until a reset. It erased alarms on acknowledgement. It gains the levels (`%IW4` to `%IW10`),
  acknowledge (`%IX0.1`), reset (`%IX0.2`), a lamp (`%QX0.1`) and a horn (`%QX0.2`).
