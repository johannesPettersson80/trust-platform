### Changed

- `SIZEOF` of a structure without `{attribute 'pack_mode'}` counts the padding of natural alignment, the layout of
  pack mode 8, as CODESYS and TwinCAT 3 lay a structure out at that pack mode (truST counts a `STRING[n]` as `n` bytes,
  where CODESYS counts `n + 1`): `SIZEOF(STRUCT b : BOOL; i : INT; END_STRUCT)` is 4, was 3, and
  `SIZEOF(STRUCT f : LREAL; d : DINT; s : SINT; END_STRUCT)` is 16, was 13. A buffer or a copy sized with `SIZEOF` of
  such a structure now covers all of it. A frame that must match a device's bytes exactly, such as a telegram, takes
  `{attribute 'pack_mode' := '1'}`, whose `SIZEOF` has no padding.
- A structure takes its `SIZEOF` bytes wherever a program lays it out:
  - In a `STRUCT OVERLAP`, an array of a structure strides by the structure's `SIZEOF`: in an `ARRAY[0..2]` of a
    `DINT, BOOL` structure, element 1 now starts at byte 8, was 5. A packed structure that holds such a structure
    keeps its end padding, and a structure that holds a packed one lies as `SIZEOF` lays it out.
  - In a relatively addressed structure, a field that is a structure spans its padding: a field at `%B5` after a
    `DINT, BOOL` structure at `%B0` is now refused as an overlap, as a field at `%B4` was.
  - The runtime's size of a structure or a union value is its type's `SIZEOF`: a union's largest variant, and a
    packed structure's size by its pack mode.
