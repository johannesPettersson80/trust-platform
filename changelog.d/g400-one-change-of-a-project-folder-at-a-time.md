### Fixed

- Two deployments to one runtime at once can no longer damage its program store: a deployment, an install or a
  rollback holds the project folder's lock from its first read to its last write, and another one is refused
  meanwhile. Two at once, such as from two web IDEs, could each remove the bundle the other had made
  `current`, so the next start found no program.
