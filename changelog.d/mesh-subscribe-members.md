### Fixed

- A mesh subscription in `[runtime.mesh.subscribe]` now writes a member of the program, such as `Main.Tank.Level`,
  or an array element, such as `Main.Levels[2]`, as specification 11 "Data sharing" says; each of its samples used
  to be refused. A sample for a constant is now refused with a `write_rejected` event, and the constant keeps its
  value; it used to be overwritten.
