### Fixed

- A typed literal keeps its sign where a declaration needs its number: `ARRAY[INT#-2..1]`,
  `INT (INT#-5..INT#5)` and two constants `INT#-5` and `INT#5` as labels of one `CASE` build. Before,
  the check read `INT#-5` as 5 and refused them.
- A `CASE` label is any constant: one with its namespaces in front, `Errors.ERR_OK:`, a `BOOL` one, and
  one without an initial value. Before, these were refused.
- A constant without an initial value can be the initial value of a variable. Before, the check called
  it a mutable dependency.
