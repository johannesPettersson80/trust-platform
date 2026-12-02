### Fixed

- Deploying an HMI to a runtime checks its bindings against the program the runtime runs, read from
  the program's image. The runtime compiled the project folder's source files instead. After
  `trust-runtime ctl install` or a deployment of an image alone, those need not be the program that
  runs, and when they did not compile, every bundle was refused.
