### Fixed

- **A project whose data types name each other through a pointer or a reference across files builds when a third
  file uses them** (specification 26 §3). The third file reported a false "cyclic project type import" error, which
  stopped the build, and lost the member's type, so a type error of its own went unreported.
- **A fault of a data type is reported once, by the file that declares it** (specification 26 §3). Each file that
  used another file's structure reported that structure's faults again, such as an unknown member type or a field
  declared twice, at the other file's offsets, which in the using file pointed at unrelated text or past its end.
