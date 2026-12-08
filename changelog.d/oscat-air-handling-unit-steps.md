### Fixed

- OSCAT example `hvac_air_handling_unit`: a PI controller holds the supply at the scheduled setpoint (4 K
  lower in economy), and a tripped freeze stat stops the fan, closes a new outdoor air damper output
  (`%QX0.2`) and opens the valve fully; alarms hold until a reset (`%IX0.3`). The supply settled well below
  its setpoint, and a tripped coil got freezing air.
