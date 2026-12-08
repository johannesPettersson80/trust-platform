### Added

- The control request `program.sources` names the sources of the running program, each with the SHA-256 of the
  text its image holds, so tools can tell which files differ; on a chip the hashes are `null` unless `[build]
  embed_source = true`.
