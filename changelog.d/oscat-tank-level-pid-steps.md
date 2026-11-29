### Fixed

- The OSCAT example `tank_level_pid` ran its PID controller in manual at 35 % against a level that never moved, and
  set it up in every scan. Both projects now run the controller in automatic on a simulated tank (1.25 times the
  inlet valve's opening, a 20 s lag), with an integral time of 10 s instead of 1 s, and set it up once; new
  multi-cycle tests fill the tank from 42 % and find it at 75 % with the valve at 60 % after 120 s, the level never
  above 77 % on the way.

### Changed

- The OSCAT example `tank_level_pid` walks through both of its projects step by step, with the output of real test
  runs. The two short READMEs of its projects are gone.
