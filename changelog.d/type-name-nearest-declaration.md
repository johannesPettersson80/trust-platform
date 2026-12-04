### Fixed

- A type name now names its nearest declaration in the running program, as it does in the editor: a type
  of the POU's own namespace, or one that a `USING` directive of the POU or of its namespace brings in,
  comes before a global type of the same name. Before, the runtime build took the global type without an
  error, also for a function block's base after `EXTENDS`, so the program used another type than the one
  the editor showed. The editor now finds the nearest declaration also when the declarations are in
  different files of the project.
- A `USING` directive in the global namespace now brings in a function block named like a standard one,
  such as `TON`, before the standard block (IEC 61131-3 Table 66). A type name that one scope's `USING`
  directives bring in from two namespaces is reported as ambiguous, no longer as a type that cannot be
  resolved.
