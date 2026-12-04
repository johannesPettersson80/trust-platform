### Fixed

- `SIZEOF` of a structure that holds a `STRUCT OVERLAP` counts the overlap at the byte after the
  member before it, where the program stores it. It counted the overlap at its most aligned
  member's alignment, so a `BYTE` and then an overlap of a `DINT` took 8 bytes by `SIZEOF` and 5 in
  the program's storage (specification 29 §1).
