### Fixed

- A global variable written with its namespace in front, such as `GVL.Level`, is always that
  variable. Before, a function, block or program that had a variable `Level` of its own read and
  wrote its own instead, and the build gave no message.
