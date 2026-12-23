### Changed

- A build refuses two dependencies of one name that lie at different places, such as two libraries that each bring
  a `motion` from a folder of their own, and names both places. It took the one that it found first for all of
  them.

### Fixed

- Starting the simulator in VS Code waits for a build of the project that runs in a terminal. Both wrote the same
  files, so that one of them could fail or start a mixed program.
