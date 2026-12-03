### Fixed

- The browser IDE's **Deploy** now deploys. The IDE server builds the project for the connected
  runtime's computer or board, stops the runtime's program, installs the new program and starts it
  cold, and the task panel shows each step. It deploys the image that its build wrote for the
  runtime's target, never one that a Build started meanwhile wrote for this computer or another
  target. One deployment runs at a time: while one runs, another is refused with the running task's
  number. Before, the browser sent the project's sources without a program, so a running runtime
  refused every deployment and a stopped one started its old program again. A refused deployment now
  starts the program that ran before again with a warm restart. The deployment is decided in Rust
  behind `POST /api/ide/deploy` (specification 11, "Unified Web IDE deploy contract").

### Removed

- The web route `POST /api/deploy/proxy`, through which the browser IDE forwarded a deployment to
  another runtime. The IDE server now sends the deployment itself.
