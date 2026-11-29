### Fixed

- The OSCAT example `hvac_air_handling_unit` controlled its supply temperature with the proportional part alone and a
  deadband that shut the heating valve inside it, so the supply settled well below its setpoint; economy and comfort
  differed only in their gains and deadbands; a tripped freeze stat left the fan blowing freezing air across the coil;
  a smoke alarm kept the heating valve shut even when the freeze stat tripped; its OOP alarms held until the PLC
  restarted and its classic ones not at all; it had no output for the outdoor air damper; and its classic program had
  no inputs or outputs and set the unit up in every scan. Both projects now hold the supply temperature with a PI
  controller (OSCAT's `CTRL_PI` in the classic block, the OOP library's `PidController` in the OOP one), one for every
  mode, at the scheduled setpoint in comfort and 4 K lower in economy, with a 20 % minimum valve below -5 °C outdoors;
  a tripped freeze stat stops the fan, closes a new outdoor air damper output (`%QX0.2`) and opens the valve fully,
  whatever else happens; smoke or a fan fault stops the fan and closes the damper; each alarm holds until a reset
  (`%IX0.3`) once its cause has gone; and the safe states close the damper too. New multi-cycle tests play the unit's
  coil in both modes, trip the freeze stat, raise smoke and fail the fan, with every value worked out by hand.

### Changed

- The OSCAT example `hvac_air_handling_unit` walks through both of its projects step by step, with the output of real
  test runs. The two short READMEs of its projects are gone.
