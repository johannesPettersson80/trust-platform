### Fixed

- OSCAT example `robotic_palletizer_command_state` runs a real handshake with its robot: a job number (`%QW2`)
  and start, its done (`RobotDone`, `%IX0.4`), four boxes per pallet, the pallet conveyor (`%QX0.2`), a reject
  on a missed pick and a fault reset (`%IX0.5`). It never got past its first pick.
