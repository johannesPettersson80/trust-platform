### Changed

- The OSCAT examples' README is an index of the 49 example pairs, and the README of each pair walks through
  both of its projects step by step with the output of real test runs, which CI compares; the projects' short
  READMEs are gone. Several programs now set their objects up once instead of in every scan, and tests that no
  defect could fail now check values worked out by hand. The cold storage example's alarm is now `WarmAlarm`
  (it was `DoorAlarm`), the cooling tower shows its fan's run time and starts, and the weather station asks
  `DEG_TO_DIR` for three digits, sixteen points, as upstream OSCAT defines.
