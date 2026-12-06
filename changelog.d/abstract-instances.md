### Fixed

- An array of an `ABSTRACT` class or function block, a structure's or union's member of one, and a
  function's or method's result or a property's value of one are now errors (E202), as a variable
  of the abstract type itself already was: each holds instances of a type that can have none. An
  input or in-out parameter may still have the abstract type itself, though not an array of it, and
  a reference or pointer may still refer to it (IEC 61131-3 Ed.3 §6.6.5.8.2).
- A `VAR_EXTERNAL` of an abstract type is no longer reported as a second error: the error stands at
  the global's own declaration.
