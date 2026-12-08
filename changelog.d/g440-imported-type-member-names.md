### Fixed

- A data type used from another file resolves its members' types where it is declared, through its own file's
  `USING` directives, not those of the file using it. A valid project could report a missing field or an
  unknown type, or give a member the wrong type, depending on how its files were split.
