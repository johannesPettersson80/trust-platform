### Added

- A client can hold a runtime for its deployment (`deployment.hold`, Admin), naming the hold in its
  `program.install`, `firmware.install`, `restart`, `device.reset` and web deployment and rollback. Meanwhile
  those requests from other clients are refused with `deployment_held` and change nothing; a stop is never
  refused. An install, deployment or rollback without a hold holds the runtime itself until answered. The hold
  ends when the holder starts the program, at `deployment.release`, 60 seconds after its last request, or when
  the runtime ends; it works the same on a computer and a board.
