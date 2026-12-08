### Fixed

- The HMI Builder's check of a method command, run by the editor and `trust-runtime hmi check`, refuses what
  the runtime refuses, with its message: a fixed text longer than its input's `STRING[n]`, and a method that
  takes a function block instance or an `ARRAY[*]` ("HMI methods accept only input parameters"). A command
  with several faults is refused for the same first fault as a deployment.
