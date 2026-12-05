### Fixed

- **A data type used from another file names its members' types where it is declared** (specification 04 §9, rule 5).
  A structure such as `NAMESPACE Lib USING Other; TYPE Item : STRUCT x : Thing; END_STRUCT END_TYPE` gave its
  member `Other.Thing` in its own file, but a program in another file read `Thing` as if it were written in the
  program: through the program's own `USING` directives, then as the global `Thing` before `Lib.Thing`, and never
  through the structure's file's `USING Other`. So a valid project could report a missing field or an unknown type,
  or give a member the wrong type, depending on how its files were split.
