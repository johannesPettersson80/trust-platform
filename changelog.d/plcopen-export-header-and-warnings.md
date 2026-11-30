### Fixed

- `trust-runtime plcopen export` no longer warns that it skipped a project's `TYPE` blocks and
  configurations while the XML it writes holds them; it still warns about each one it leaves out
  (specification 14, Appendix C).
- The export's `creationDateTime` is a date and time, such as `2026-11-30T10:32:44Z`, as PLCopen
  TC6 XML requires, instead of the seconds since 1970.
- `trust-runtime plcopen export --project .` names the project after its folder in the XML's
  `contentHeader` instead of `project`.
