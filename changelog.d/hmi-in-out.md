### Fixed
- `trust-runtime hmi check` and the HMI Builder no longer take a binding to a function block's
  `VAR_IN_OUT`, which refers to the variable that the block's call passes, as one to a value of its
  declared type while deployment refuses the same page. The variable picker no longer offers an
  in-out, and every check refuses a binding to one, or to a field of one, with `"Main.V.Demand" is
  not a variable of the program`; bind the variable that the call passes (specification 39 §7
  item 2).
