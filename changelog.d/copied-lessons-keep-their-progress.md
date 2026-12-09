### Fixed

- A lesson copied with **Copy to folder…** keeps showing **Opened** in the examples gallery after VS Code
  opens the copy, and its **Open existing project** keeps offering the copy. The language server now
  records each copy in the extension's storage before the window switches to it; VS Code could lose
  the value that the extension wrote just before that switch. Progress and copies recorded by earlier
  versions still count (specification 25 §3.1 and §11.6).
