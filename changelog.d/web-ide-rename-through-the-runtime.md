### Fixed

- Rename symbol in the Web IDE of a released runtime said that it was not available: it used an analysis engine in
  the browser, which no released runtime carried. Where that engine was present, it renamed the symbol only in the
  open tabs, so a file that no tab held kept the old name. The runtime now renames the symbol in every file of the
  project, after the IDE has saved the open tabs, and a rename that it refuses names the reason and changes no file.
