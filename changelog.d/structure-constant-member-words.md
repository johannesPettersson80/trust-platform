### Fixed

- A member of a constant whose type holds members (a structure, a union, or an array of either), used where a value
  is needed at compile time, is now refused with one error that says why: `'Limits.Count' is part of the constant
  'Limits', which has no value at compile time: use an elementary constant here`. This covers an array's bound, a
  subrange's limit, a string's length, a `CASE` label and an elementary initial value. Before, the editor said
  "undefined constant 'Count'", "case label must be a literal, enum value, or constant" or "undefined identifier
  'High'", and a constant's own initial value had two errors (specification 03 §3).
