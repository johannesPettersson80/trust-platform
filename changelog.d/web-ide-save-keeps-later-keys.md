### Fixed

- Web IDE: keys typed while a file was being saved were counted as saved, and their browser draft was
  removed, so the file kept the earlier text and closing the tab or reloading the IDE lost them. They
  now stay unsaved, with their draft, and the next save writes them. A tab's saves also run one at a
  time, so over a slow link a save no longer fails as a conflict with the tab's own earlier save
  (specification 11, "Unified Web IDE editor save contract").
