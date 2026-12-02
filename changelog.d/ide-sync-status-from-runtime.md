### Fixed

- The browser IDE's sync badge now shows whether the connected runtime runs the project's sources,
  from the runtime's own report of its program (`program.sources`): In sync, Modified with the files
  that differ, Not deployed when the runtime holds no program, or Unknown when it does not report.
  It showed Not deployed for any program that was not deployed from the same browser session, such
  as one started with `trust-runtime run`, and its rule was JavaScript; the IDE server now decides
  (specification 11, "Unified Web IDE program sync contract").
