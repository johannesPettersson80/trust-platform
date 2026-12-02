### Fixed

- A folder added to a multi-root workspace while the editor runs (File > Add Folder to Workspace) is now indexed as a
  project of its own at once, and a removed folder's files leave the analysis, but the open ones. Before, the language
  server read the workspace folders only when it started: an added folder's files stayed out of the analysis, or were
  judged in an enclosing folder's project, until it restarted.
