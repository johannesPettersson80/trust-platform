### Fixed

- A mesh subscription in `[runtime.mesh.subscribe]` now writes a member of the program, such as `Main.Tank.Level`,
  or an array element, such as `Main.Levels[2]`, as specification 11 "Data sharing" says; each of its samples used
  to be refused. A sample for a constant is now refused with a `write_rejected` event, and the constant keeps its
  value; it used to be overwritten. In VS Code, a `subscribe` value that names a constant is underlined as a warning,
  `` `Main.Limit` is a constant: the runtime refuses each sample for it. ``, and one that names an array element links to
  its array, as in `publish`.
