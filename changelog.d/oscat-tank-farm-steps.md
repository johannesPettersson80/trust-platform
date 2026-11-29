### Fixed

- The OSCAT example `tank_farm_transfer_skid` erased its alarms on acknowledgement, and a test pinned that; its alarms
  were fixed in the code rather than measured, as the program never passed the tanks a level; its high alarm went off
  only below 5 %; its area stop never let go; and its program walked the tree with the variable bound to the area
  input, overwriting it. Both projects now raise each tank's high alarm above 90 % and clear it below 85 % (OSCAT's
  `HYST`, the OOP library's `HysteresisSwitch`), keep a new alarm unacknowledged until it is acknowledged, even after
  it clears, never let an acknowledgement clear an active alarm, and hold an area stop until a reset. The OOP nodes
  take `StopTransfers`, `ResetStops` and `Acknowledge` down the tree. New inputs carry the four levels (`%IW4` to
  `%IW10`), the acknowledgement (`%IX0.1`) and the reset (`%IX0.2`); new outputs drive the alarm lamp (`%QX0.1`) and
  the horn (`%QX0.2`). New multi-cycle tests raise, acknowledge and clear alarms and stop one area, with every cycle
  worked out by hand.

### Changed

- The OSCAT example `tank_farm_transfer_skid` walks through both of its projects step by step, with the output of real
  test runs. The two short READMEs of its projects are gone.
