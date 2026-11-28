### Fixed

- The OSCAT example `irrigation_sun_clock` gave its calendar one fixed instant, so its night flag, and with it the
  permission to water, never changed. Both projects now run a clock, OSCAT's `RTC_2` (the OOP library's `RtcClock`),
  set once, and a new test in each takes it across sunset in simulated time, one second a cycle: no watering at
  21:59 in Stockholm on 1 July, watering at 22:15, and sun times within 5 minutes of NOAA's.

### Changed

- The OSCAT example `irrigation_sun_clock` walks through both of its projects step by step, with the output of real
  test runs. The two short READMEs of its projects are gone.
