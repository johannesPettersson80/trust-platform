### Fixed

- A function, function block, class or program of a namespace runs its own statements when another namespace
  has a POU of the same name; `A.Helper()` could run the global `Helper`'s statements.
