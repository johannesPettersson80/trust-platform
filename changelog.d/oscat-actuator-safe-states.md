### Fixed

- Thirteen OSCAT example projects left outputs that drive an actuator out of their safe state, so a stop or a fault
  of the runtime left them as they were: the airport's diverter, the battery cabinet's inverter enable and fire
  isolation, pump and fan speeds, the cooling tower's fans, basin heater and bleed, a drain valve, the cleanroom's
  supply damper, the air handling unit's heating valve, reject gates, the silo's diverters, the tunnel oven's conveyor
  and the tunnel washer's release, rinse, hold and reject. Each now has a safe state, chosen by practice: drives,
  heaters, valves and diverters off, the battery isolated as its fire input does, and the cleanroom's supply damper and
  the air handling unit's heating valve fully open, for the suite's pressure and against frost. A new test checks that
  every output of an OSCAT project that drives an actuator has a safe state.
