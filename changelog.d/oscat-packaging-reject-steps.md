### Fixed

- The OSCAT example `packaging_reject_pulse` drove its reject solenoid with a pulse generator (`GEN_PULSE`, the OOP
  library's `PulseGenerator`) while a defect was seen: the first stroke came 500 ms after the defect, by when the
  package had passed, and the solenoid struck again every 650 ms for as long as the defect lasted. Both projects now
  run a reject station that fires once per defect, on its rising edge, for 150 ms, with OSCAT's retriggerable pulse
  `TP_X`, and count the rejects (`COUNT_DR`, the OOP library's `DwordCounter`); the task runs every 10 ms instead of
  50 ms, so the stroke is right to 10 ms. New multi-cycle tests follow the solenoid through short, long and close
  defects.

### Changed

- The OSCAT example `packaging_reject_pulse` walks through both of its projects step by step, with the output of real
  test runs. The two short READMEs of its projects are gone.
