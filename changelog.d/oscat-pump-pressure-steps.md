### Fixed

- The OSCAT example `pump_pressure` ran its PID controller in manual at 60 % against a pressure that never moved,
  and set its components up in every scan. Both projects now run the controller in automatic on a simulated pump
  line (12 bar at full speed, a 2 s lag) and set it up once; new multi-cycle tests start the pump from 0 bar and find
  it holding 8 bar at 66.7 % after 60 s, without the high-pressure alarm.

### Changed

- The OSCAT example `pump_pressure` walks through both of its projects step by step, with the output of real test
  runs. The two short READMEs of its projects are gone.
