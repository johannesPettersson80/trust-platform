### Fixed

- The OSCAT example `wastewater_aeration` aerated backwards: its demand for air came on above 2 mg/l of dissolved
  oxygen and went off below 1 mg/l, and its tests asserted it. The demand is now the opposite of high oxygen, on
  below 1 mg/l until the oxygen is back above 2 mg/l, in both projects (an aeration block the tests can drive; the
  OOP program sets it up once). A new multi-cycle test follows the blower through high, middling and low oxygen:
  pulses of 2 s on and 3 s off, starting with the pause, and a stop in the middle of a pulse when the demand goes.

### Changed

- The OSCAT example `wastewater_aeration` walks through both of its projects step by step, with the output of real
  test runs. The two short READMEs of its projects are gone.
