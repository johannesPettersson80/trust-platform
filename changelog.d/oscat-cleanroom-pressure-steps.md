### Fixed

- The OSCAT example `cleanroom_pressure_strategy_composite` walks through both of its projects step by step, with
  the output of real test runs: the pressure modes as strategies and the rooms as a composite. Its damper
  saturation test claimed a clamp at 100 % but never reached it and asserted only that the command stayed between
  0 and 100 %, which held whatever the code did; it now checks 50 %, 70 %, 100 % and 0 %, worked out by hand, and a
  new classic test checks the damper command in each mode. The OOP program set its controller up in every scan; it
  does it once. The two short READMEs of its projects are gone.
