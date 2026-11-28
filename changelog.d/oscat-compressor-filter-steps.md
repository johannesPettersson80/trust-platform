### Changed

- The OSCAT example `compressor_pressure_filter` walks through both of its projects step by step, with the output
  of real test runs, and tests what its filter is for: in simulated time, a pressure that pulses between 7 and
  11 bar every 100 ms reaches the alarm as 9 bar with a small ripple, and the alarm at 10 bar stays off. Its OOP
  filter test asserted only that one output lay between 0 and the input; the new test replaces it. The two short
  READMEs of its projects are gone.
