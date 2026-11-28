### Fixed

- The OSCAT example `wind_speed_alarm`: its classic test compared `MS_TO_BFT` with itself, which passes whatever it
  gives; it now checks 10 m/s against force 5, worked out from the Beaufort formula. A new multi-cycle test in each
  project blows a gust through the alarm in simulated time (on with the gust, held at 5 m/s inside the 3 to 8 m/s
  band, off at 2 m/s), with the force at each speed. The OOP program sets its components up once.

### Changed

- The OSCAT example `wind_speed_alarm` walks through both of its projects step by step, with the output of real test
  runs. The two short READMEs of its projects are gone.
