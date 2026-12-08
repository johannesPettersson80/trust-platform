### Fixed

- `SIZEOF` of a structure that holds a `STRUCT OVERLAP` counts the overlap where the program stores it: a
  `BYTE` and then an overlap of a `DINT` is 5 bytes, not 8.
