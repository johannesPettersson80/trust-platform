### Fixed

- A change of a module's field on the Web IDE's Hardware canvas now changes that value of the
  module's driver in `io.toml` and nothing else: the comments, the other drivers (a second driver of
  the same name among them), `enabled = false` and the safe state stay as they were written. Before,
  the canvas saved the whole configuration rebuilt from its modules, which kept one driver of each
  name. A field left empty now leaves the parameter out, so the driver's default applies, instead of
  saving 0. The edits go through the new `POST /api/ide/io/edit` and, in the standalone IDE,
  `POST /api/config-ui/io/edit` (specification 11, I/O configuration routes).
