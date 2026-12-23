### Fixed

- The build follows the calls that Rust code makes through function pointers (`fn(i32) -> i32`). A
  recursion through one is refused with the names of its functions, like every other recursion through
  Rust: it was built, and ended the whole runtime when it used up the stack, without a fault and without
  the safe state. The stack in a program's memory figure now includes what a function called through a
  pointer takes. (Specification 48 RU-18, specification 44 §8.5.)
- A Rust function that hands on another function's address does not call it. A build for x86-64 took
  it for a call and refused such a crate with "call each other" when the other function calls the first
  one, while every other target built it. (Specification 44 §8.5.)
- The build refuses `unsafe` code in a crate that a project's Rust code depends on, also when the crate's
  manifest sets the type of its library (`crate-type = ["rlib"]`), whose sources it did not read.
  (Specification 48 RU-20.)
- A Rust POU may keep its in-outs (`InOut`) and references (`Ref`) in structures and lists. Such a crate
  was refused with "the module has writable data in .data" whenever the compiler could not tell at build
  time which variable each of them names. (Specification 48 RU-29.)
