### Changed

- The OSCAT example `cooling_tower_facade_template` walks through both of its projects step by step, with the
  output of real test runs. Its classic project is now a classic function block, with inputs and outputs instead of
  a method, and counts the fan's run time with OSCAT's `ONTIME`; the OOP cell, whose `OntimeMeter` counted a run time
  that nothing could read, shows it as `FanRunSeconds` and `FanStarts`. A new test in each project counts the fan's
  run time in simulated time across a stop and a restart. The two short READMEs of its projects are gone.
