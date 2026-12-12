### Fixed

- The historian names an array's elements by their declared subscripts, as Structured Text writes
  them: `Main.Levels[1]` is the first element of `Levels : ARRAY[1..3] OF REAL`, and
  `Main.Grid[0,2]` an element of a two-dimensional array. It numbered them from 0 whatever their
  bounds, so an HMI trend whose history came from the historian, and an alert on an element, read
  the wrong element. Samples recorded before keep their old names.
- An `include` entry of `[runtime.observability]` that names an element, such as
  `Main.Levels[2]`, records it: an entry records the name that it equals as well as the names that
  it matches as a glob pattern.
- The `[runtime.observability]` examples in the `runtime.toml` reference name a program's variable
  as `Main.Pressure`, as the historian records it.
