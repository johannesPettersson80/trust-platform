### Fixed

- `trust-runtime plcopen export` no longer warns that it skipped a project's `TYPE` blocks and
  configurations while the XML it writes holds them. It warns, by name, about each type it leaves
  out, such as one whose declaration `END_TYPE` follows on the same line (specification 14,
  Appendix C).
- The export reads comments in `TYPE` blocks and after `END_CONFIGURATION`: a comment line before a
  declaration no longer becomes part of the type's name in the XML, and a comment after `END_TYPE`
  or `END_CONFIGURATION` no longer merges the next block into it.
- The export's `creationDateTime` is a date and time, such as `2026-11-30T10:32:44Z`, as PLCopen
  TC6 XML requires, instead of the seconds since 1970.
- `trust-runtime plcopen export --project .` and `--project ..` name the project after its folder
  in the XML's `contentHeader` instead of `project`.

### Changed

- The PLCopen XML example's README teaches step by step: a CODESYS import, its files and build, the
  export, an OpenPLC import with a renamed block and a skipped chart, and a round trip.
