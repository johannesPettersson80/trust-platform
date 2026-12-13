### Added

- In VS Code, a variable's name in a configuration file follows a rename in the program's sources
  (specification 25 §12.6): renaming a variable, a member, a program instance, a global or a
  namespace renames each part of a name in `runtime.toml`, `io.toml`, `opcua_client.toml` and
  `ads.toml` that names it, and nothing else in the file, so renaming the program instance `Main`
  to `Line1` changes the mesh's `Main.Tank.Level` to `Line1.Tank.Level`. Find All References lists
  these parts beside the references in the sources. The HMI Builder's renaming of equipment, which
  renames as Rename Symbol does, follows as well.
