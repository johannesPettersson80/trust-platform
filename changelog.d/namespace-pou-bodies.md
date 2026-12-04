### Fixed

- A function, function block, class or program of a namespace now runs its own statements, and its
  methods theirs, in the running program when a POU of the global namespace or of another namespace has
  the same name. Before, the build took the statements of the first POU of that name in the sources, so
  `A.Helper()` could run the global `Helper`'s statements, without an error.
