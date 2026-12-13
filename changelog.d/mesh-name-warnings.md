### Added

- The runtime and `trust-runtime validate` warn of each `[runtime.mesh]` name that takes nothing
  (`mesh_name_unmatched`): a `publish` entry that names no variable, member or array element, or names an instance,
  and a `subscribe` value that names nothing a sample can be written to, such as a misspelt name or a constant. The
  runtime warns as it starts and again when a `restart` loads the program again. It published nothing for such an
  entry and dropped the samples of such a value without a word.
