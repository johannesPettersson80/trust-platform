### Changed

- The OSCAT example `conveyor_pulse` walks through both of its projects step by step, with the output of real test
  runs, and tests the pulse train it is for: in simulated time, a generator of 500 ms each way is high from 500 ms to
  1 s and from 1.5 s, and low at once when the conveyor is disabled in the middle of a pulse. Its tests checked the
  output only while the generator was disabled. The two short READMEs of its projects are gone.
