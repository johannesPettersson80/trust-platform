### Changed

- `SIZEOF` of a structure without `{attribute 'pack_mode'}` counts the padding of natural alignment, as
  CODESYS and TwinCAT 3 lay a structure out at pack mode 8: `SIZEOF(STRUCT b : BOOL; i : INT; END_STRUCT)` is
  4, was 3. A buffer or copy sized with `SIZEOF` now covers all of it; a frame that must match a device's
  bytes takes `{attribute 'pack_mode' := '1'}`. The layout follows everywhere: arrays of structures in a
  `STRUCT OVERLAP` stride by `SIZEOF`, relatively addressed fields span their padding, and a union's runtime
  size is its largest variant's.
