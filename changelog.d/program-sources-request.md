### Added

- The control request `program.sources` names the sources of the program a runtime runs: each file
  by its label with the SHA-256 of the text its image holds, and the hash of all the sources that the
  image's header carries. A tool can tell from it which of a project's files differ from the running
  program. Computers and chips answer it alike; a chip's image holds no texts unless its project
  sets `[build] embed_source = true`, so each file's SHA-256 is `null` there (specification 34 §11.2).
