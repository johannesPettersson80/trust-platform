### Fixed

- `trust-runtime plcopen export` warns by name about each type it leaves out instead of claiming it skipped
  every `TYPE` block, reads comments in and after `TYPE` blocks and configurations, writes `creationDateTime`
  as a date and time as PLCopen TC6 XML requires, and names a project given as `.` or `..` after its folder.

### Changed

- The PLCopen XML example's README teaches step by step: a CODESYS import, the export, an OpenPLC import and a
  round trip.
