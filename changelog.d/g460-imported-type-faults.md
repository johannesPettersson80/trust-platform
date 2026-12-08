### Fixed

- A project whose data types name each other through a pointer or reference across files builds when a third
  file uses them, instead of a false "cyclic project type import" error.
- A data type's fault is reported once, by the file that declares it, not again at unrelated places in each
  file using it.
