### Fixed

- The HMI Builder offers and checks every variable of a function block or class instance whatever its access
  specifier, as `hmi check` and deployment bind them; it called a binding to a `VAR`, `PRIVATE` or `PROTECTED`
  member "not declared yet".
- The HMI Builder reads declarations under the project's `vendor_profile`, so under the CODESYS rules a
  command to a method without an access specifier is not refused as not public.
- A binding to a variable of the wrong kind is refused in the runtime's words, such as `"Main.Levels" is
  ARRAY; a value's value needs a single value`.
