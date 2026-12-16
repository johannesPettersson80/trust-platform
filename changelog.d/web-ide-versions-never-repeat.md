### Fixed

- A Web IDE tab that still showed a file which was then deleted and created again, renamed away
  and replaced, or deleted outside the IDE and created again, could save over the new file: the
  new file started again at version 1, the version that the tab held. A path's versions now never
  repeat while the runtime runs, so such a save is refused as a conflict.
