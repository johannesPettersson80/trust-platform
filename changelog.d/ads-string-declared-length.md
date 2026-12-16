### Fixed

- The ADS server publishes a `STRING` global with its declared length, as TwinCAT does: a
  `STRING[255]` is the type `STRING(255)` of 256 bytes, whatever text it holds (specification 11,
  "ADS server runtime publication and lifecycle"). It was sized by the text that it held when the
  symbol table was built, at least 80 characters, so once the program wrote a longer text, reads
  of it failed until the table was rebuilt. An array of `STRING`s whose texts differed in length
  past 80 characters was left out; it is now published. A `STRING` declared longer than
  `max_string_bytes` is no longer published with its length cut to that limit; it is left out.
- An ADS array symbol's type names its bounds, as `ARRAY [1..2] OF INT`, so that the data type
  table gives each array its own bounds and size. Hovering a pattern of the ADS server's `expose`
  in VS Code lists the globals that the server publishes by their declared types and the file's
  `max_string_bytes`.
