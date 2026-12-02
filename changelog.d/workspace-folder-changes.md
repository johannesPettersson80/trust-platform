### Fixed

- A folder added to a multi-root workspace while the editor runs (File > Add Folder to Workspace) is now indexed as a
  project of its own at once, and a folder removed from it is no project any more: its files leave the analysis, but
  the open ones, and its settings, such as its vendor profile, stop applying. Before, the language server read the
  workspace folders only when it started: an added folder's files stayed out of the analysis, or were judged in an
  enclosing folder's project, and a removed folder stayed a project, until the server restarted.
