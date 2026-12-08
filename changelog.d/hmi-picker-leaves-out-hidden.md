### Fixed

- The HMI Builder's variable picker, Tags and an equipment's dependency choices no longer list a variable
  marked `{attribute 'hide'}` or a local of a POU marked `{attribute 'hide_all_locals'}`, as the runtime and
  CODESYS leave them out. A binding or dependency that names one still holds.
