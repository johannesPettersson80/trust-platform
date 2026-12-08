### Security

- truST builds with `pin-project-lite` 0.2.19; crates.io yanked 0.2.17, whose macro accepted declarations that
  break a pinned value's drop guarantee.
