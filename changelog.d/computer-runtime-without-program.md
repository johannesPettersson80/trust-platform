### Changed

- `trust-runtime run` of a project folder that holds no program starts the runtime without one, as a
  chip without an installed program does, instead of refusing the folder (specification 11 §6.8;
  specification 34, STATE-08). The control endpoint, the web interface and the other services run,
  `status` reports `stopped` without a fault, `program.active` answers `null`, and no I/O driver is
  built and no retain file is written. `restart` is refused with `resource_not_running` and `no
  installed program: <reason>`: the reason names the missing `program.tpi` and says to run
  `trust-runtime build`, or, for a project that holds only the bytecode engine's `program.stbc`,
  says to rebuild the project. Once `program.install` has written `program.tpi`, the next `restart`
  loads and starts it. A project folder whose program the computer refuses, such as a program
  built with an earlier release that an update of truST left in it, starts the same way, with the
  refusal as the reason; the program stays in the folder and `restart` stays refused until an
  install writes another. A computer that truST was installed on over SSH can therefore run its
  runtime service before its first deployment and after an update. `validate`, `deploy` and the registry still refuse
  such a project with the same reason.
