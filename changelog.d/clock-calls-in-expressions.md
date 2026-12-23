### Fixed

- A call of `TIME()` or `CURRENT_DT()` may be followed by a space or a comment within an expression, as in
  `IF TIME() > T#5s THEN` or `TIME() - started`. It was refused with "TIME expected 0 arguments, found 1"
  unless the next operator stood directly behind the parentheses (specification 07).
