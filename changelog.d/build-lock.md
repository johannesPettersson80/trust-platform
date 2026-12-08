### Fixed

- Two builds of one project at once no longer corrupt each other: a build holds `build/.lock`, and the program
  image and its deployment record are replaced whole.
