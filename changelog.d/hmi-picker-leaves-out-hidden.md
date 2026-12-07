### Fixed

- The HMI Builder's variable picker and Tags no longer list a variable marked `{attribute 'hide'}`,
  or a `VAR` local of a POU marked `{attribute 'hide_all_locals'}`, as the runtime's variable tree
  and CODESYS's lists leave them out. A binding that names one is still checked, warned of and bound
  as before.
