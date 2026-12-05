### Fixed

- **Two deployments to one runtime at once can no longer damage its program store** (specification 34 §11.2). A
  deployment, an install or a rollback now holds the project folder's deployment lock from its first read to its
  last write, from whichever client, thread or process it comes, and one that finds the folder busy is refused with
  "another deployment, install or rollback is changing the project folder: try again when it has ended" and changes
  nothing. Before, two deployments at once, for example from two web IDEs, or from the web IDE and
  `trust-runtime ctl install`, could each remove the bundle the other had just made `current`, so that the runtime's
  next start found its program missing, and two deployments into a project folder without a store could mix their
  files.
