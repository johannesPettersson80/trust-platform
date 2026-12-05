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
- The base of a structure declared with `TYPE … EXTENDS` is now looked up as every type name is, in the
  editor and in the running program: a structure in a namespace extends its own or an enclosing
  namespace's structure of that name, or one that a `USING` directive brings in, before a global one.
  Before, the editor took the global structure, or reported the base as unknown where there was none, and
  the runtime build looked only in the structure's own namespace and then for a global one. A base
  written qualified, such as `Lib.Shape`, now gives the structure its fields in the running program;
  before, the runtime build ignored it, so a program that read an inherited field did not build.
- In a `TYPE` block that declares several types, each structure declared with `EXTENDS` now has its
  inheritance checked. Before, the editor checked the block's first type in its place, so a redeclared
  inherited field, or an enumeration declared with `EXTENDS`, was not reported.
