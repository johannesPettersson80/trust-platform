### Changed

- The OSCAT example `greenhouse_temperature` walks through both of its projects step by step, with the output of
  real test runs. Its OOP program set its switch to inverted limits and back in every scan, to show the rejection,
  so its `ConfigurationRejected` output was always TRUE; the program now sets its components up once, and a test
  of the switch shows the rejection and that the switch keeps the limits it had. A new classic test takes `HYST`
  through a day across its band. The two short READMEs of its projects are gone.
