### Fixed

- On Windows, a project with Rust POUs builds when its folder is given as a canonical path (`\\?\D:\...`), as
  trust-sim gives it.
