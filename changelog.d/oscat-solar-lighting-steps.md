### Fixed

- The OSCAT example `solar_lighting_clock` gave its calendar one fixed instant, so the lighting request never
  changed. Both projects now run a clock, OSCAT's `RTC_2` (the OOP library's `RtcClock`), set once, and a new test in
  each takes it through dawn in Stockholm on 26 April, one second a cycle: lights on at 04:55, off at 05:15, and sun
  times within 8 minutes of NOAA's (OSCAT's simplified sun makes an April day about ten minutes longer).

### Changed

- The OSCAT example `solar_lighting_clock` walks through both of its projects step by step, with the output of real
  test runs. The two short READMEs of its projects are gone.
