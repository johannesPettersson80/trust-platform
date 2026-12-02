### Fixed

- A program deployment through the runtime's `POST /api/deploy` checks the active HMI's bindings
  against the program image it brings, which is the program that will run. Before, it compiled
  only the source files that came with it, so a deployment of an image alone was not checked, and
  the bindings it broke showed as "not in running program" only afterwards. An updated HMI bundle
  that comes without a new image is checked against the running program; before, it was checked
  against the sources that came with it or, without sources, not at all.
