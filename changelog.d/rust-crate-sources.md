### Changed

- The build of a project with Rust code takes the downloaded crates that the project's `Cargo.lock` pins from the
  folders that `cargo vendor` wrote, and gives cargo no others. It compares each file with the checksum that stands
  beside the crate: a crate that was changed in `vendor/` is refused with the name of the file, since the program
  names it as the registry's. A crate that you change belongs into a folder of its own, which `[patch]` names. Packed
  crates, as cargo's `local-registry` holds them, are no longer read. (Specification 48 RU-10 and RU-91.)
