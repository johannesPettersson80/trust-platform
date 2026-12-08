### Fixed

- A type name names its nearest declaration in the running program, as in the editor: a type of the POU's
  namespace, or one that its `USING` directives bring in, comes before a global type of the same name, also
  after `EXTENDS`. The build took the global type, so the program used another type than the editor showed;
  the editor now also finds declarations in other files.
- A global `USING` brings in a function block named like a standard one, such as `TON`, before the standard
  block (IEC 61131-3 Table 66), and a name that one scope's `USING` directives bring in from two namespaces is
  reported as ambiguous.
- A structure's base after `TYPE … EXTENDS` is looked up as every type name is, and a qualified base such as
  `Lib.Shape` gives the structure its fields in the running program; every `EXTENDS` structure of a `TYPE`
  block has its inheritance checked.
