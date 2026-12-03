### Fixed

- Deploying an HMI to a runtime checks its bindings against the program the runtime runs, read from
  the program's image. The runtime compiled the project folder's source files instead. After
  `trust-runtime ctl install` or a deployment of an image alone, those need not be the program that
  runs, and when they did not compile, every bundle was refused.
- The HMI Builder's binding check, which the editor and `trust-runtime hmi check` run, takes a
  program instance that a configuration declares, `PROGRAM Plant WITH Fast : Main;`, as an
  instance of its program's type, `Main`, as the runtime does. Before, it checked a faceplate or
  a method command bound to `Plant` against a type named `Plant`.
