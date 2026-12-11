### Fixed

- Devices & Connections: the Mesh / Zenoh form of a project's mesh saves again. The fleet topology
  gave the mesh's subscribe mappings and plugin versions as lists, which the form's fields, objects
  as `runtime.toml` stores them, refused on Save with "Enter a JSON object.", with mappings or
  without. The topology now gives both as the tables that `runtime.toml` stores.
