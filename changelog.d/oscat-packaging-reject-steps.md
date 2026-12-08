### Fixed

- OSCAT example `packaging_reject_pulse` fires its reject solenoid once per defect, on its rising edge, for
  150 ms (`TP_X`) and counts the rejects, in a 10 ms task. The first stroke came after the package had passed,
  and the solenoid struck again every 650 ms.
