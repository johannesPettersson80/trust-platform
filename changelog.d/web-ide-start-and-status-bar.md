### Fixed

- The browser IDE no longer opens the first file of a project by itself, which
  for a project that had been built was the build's report,
  `build/build.json`. It shows the files that were open in the project the
  last time this browser showed it, or the welcome panel.
- A browser IDE that cannot start shows why in the editor area, in the
  runtime's words, with a Try again button. The reason showed only in the status
  line, beside a welcome panel whose actions could not work.
- The browser IDE's status bar keeps to one row: a long project path is cut in
  the middle, with the whole path in its tooltip, a long status message ends in
  an ellipsis, with the whole message in its tooltip, and the connection, the
  runtime's state and the badges no longer break onto two or three lines.
