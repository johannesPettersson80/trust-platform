### Changed

- `SIZEOF` of a structure without `{attribute 'pack_mode'}` counts the padding of natural alignment, as CODESYS and
  TwinCAT 3 do and as the running program stores it: `SIZEOF(STRUCT b : BOOL; i : INT; END_STRUCT)` is 4, was 3, and
  `SIZEOF(STRUCT f : LREAL; d : DINT; s : SINT; END_STRUCT)` is 16, was 13. A buffer or a copy sized with `SIZEOF` of
  such a structure now covers all of it. A packed structure that holds one keeps that structure's end padding, in
  `SIZEOF` and in a `STRUCT OVERLAP`'s view of it.
