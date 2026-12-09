### Fixed

- The Devices & Connections canvas drew a runtime on a board or another computer that runs the open
  project twice: once on its computer, and once as a stopped copy on this computer, and the board's
  connections had no settings from the project's files, so that a **Save** of one, while the board
  ran other settings, was refused as a changed connection. The project's configuration now joins its
  runtime on whatever computer it runs, as it does on this computer: the canvas draws the runtime
  once, and its connections' forms show and save the settings that the project's files hold
  (specification 25 §5.6).
