### Fixed

- A method of a derived function block may no longer name the base block's `VAR_IN_OUT` or `VAR_TEMP`
  variables, as IEC 61131-3 requires; such code compiled. Completion no longer offers them there.
