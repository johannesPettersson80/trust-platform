### Changed

- The language server collects a library's declarations once and shares them with every project that uses it:
  on the repository's 352 projects, opening, changing and closing 100 files took 7.2 s and 236 MB instead of
  15.7 s and 402 MB.
