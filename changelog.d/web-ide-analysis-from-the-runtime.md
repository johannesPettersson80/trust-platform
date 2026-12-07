### Fixed

- The Web IDE of a released runtime showed no diagnostics in Problems, no hover from the analysis, no highlights of a
  symbol's uses, no definition and no references, and as completion only a list of the file's own words: the browser
  asked an analysis engine of its own, which no released runtime carried. The runtime's analysis of the project now
  answers them, so a definition or a reference in a file that no tab holds is found too, and a reference that writes
  the symbol is marked `[write]`. The analysis follows the project's `vendor_profile`, as its build does, counts a
  line's characters as the editor does, also after an emoji, and leaves out a project file over the file limit instead
  of failing every definition and reference.
