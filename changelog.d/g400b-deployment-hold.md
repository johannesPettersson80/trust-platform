### Added

- **A client can hold a runtime for its deployment, so that no other client installs, rolls back or starts a program
  until the deployment has ended** (specification 34 §11.2, "The deployment hold"). The control request
  `deployment.hold` (Admin) gives the hold, and the client names it in the `hold` member of its `program.install`,
  `firmware.install`, `restart` and `device.reset`, and of the web interface's deployment and rollback. While the hold
  lasts, those requests from every other client are refused with `deployment_held`, "another client is deploying to
  this runtime: try again when its deployment has ended", and change nothing; a stop is never refused. An install, a
  deployment or a rollback that names no hold holds the runtime itself until it has been answered, so that no client
  is given the hold in the middle of it. The hold ends when the holder starts the program, at `deployment.release`,
  60 seconds after the runtime last received a request that named it, or when the runtime ends. It works the same on
  a computer and on a board.
