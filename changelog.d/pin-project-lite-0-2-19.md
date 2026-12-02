### Security

- truST now builds with `pin-project-lite` 0.2.19, which `tokio` and the other async crates that truST
  builds with use. crates.io yanked the 0.2.17 that truST built with: 0.2.19 fixes parsing bugs through
  which the macro accepted declarations that break the drop guarantee of a pinned value or bypass its
  checks.
