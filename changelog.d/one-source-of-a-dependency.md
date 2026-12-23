### Changed

- A build refuses two dependencies of one name that lie at different places, such as two libraries that each bring
  a `motion` from a folder of their own, and names both places. It took the one that it found first for all of
  them.

### Fixed

- Starting the simulator in VS Code waits for a build of the project that runs in a terminal. Both wrote the same
  files, so that one of them could fail or start a mixed program.
- **Conflicting libraries.** The build and the editor name both folders when a library selects a
  second copy of itself under a name that differs only in capital letters or surrounding spaces.
- **Download and Online Change.** Both check the SHA-256 of the file against the build's JSON
  report and ask you to try again if another build replaced it before the transfer.
- **Simultaneous builds.** Building, testing, measuring and generating Rust declarations now
  take turns so one command cannot replace the Structured Text bindings while another compiles them.
