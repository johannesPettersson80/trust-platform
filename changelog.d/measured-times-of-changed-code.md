### Fixed

- A measured time of a Rust POU (`trust-dev rust bench`) becomes out of date with every file that the
  image's Rust code comes from: also with a crate in a folder, a crate that a cargo configuration takes, a
  library's crate and a file outside `src/` that the code includes. Such a change went unnoticed, and a
  `production` build took the time of the older code (specification 48 RU-48). Measurements recorded by an
  earlier release count as out of date once: run `trust-dev rust bench` again.
