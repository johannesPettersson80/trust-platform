### Fixed
- The HMI Builder offers and checks every variable that a function block or class instance holds,
  whatever its access specifier: a `VAR`, which the IEC rules make `PROTECTED`, and a `PRIVATE` or
  `PROTECTED` member are bound as `trust-runtime hmi check` and deployment bind them, where the
  editor called a binding to one "not declared yet" (specification 39 §7 item 2).
- The HMI Builder reads a project's declarations under its `vendor_profile`, so under the CODESYS
  rules a button's command to a method declared without an access specifier is no longer refused
  as not public (specification 39 §7 item 6).
- The HMI Builder refuses a binding to a variable of the wrong kind in the runtime's words, naming
  its type as the runtime does, for example `"Main.Levels" is ARRAY; a value's value needs a single
  value` (specification 39 §7 item 6).
