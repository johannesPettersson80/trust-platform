### Fixed

- An OPC UA client point fills a variable of each type that the server publishes under the point's type:
  `SINT`, `USINT`, `BYTE`, `WORD`, `DWORD`, `LWORD`, `WSTRING`, `CHAR`, `WCHAR` and an enumeration, by its
  value's name. Such a point started, but the program never got a value. A value that the variable cannot
  hold, such as 300 for a `BYTE`, reports a fault with the reason. (Specification 11, "OPC UA client
  configuration, trust, and one-shot operation integrity".)
- A `read_write` point of the OPC UA client no longer writes a text back to the server that it had cut to
  the variable's `STRING`.
- A text that is null at the OPC UA server is an empty text in the program, which got the six characters
  `[null]`.
- An ADS client point on an enumeration, or on an array of one, exchanges the number of the enumeration's
  value. Such a point started, but no value came or went. (Specification 11, "ADS client configuration
  and activation".)
- A value of an ADS point that its variable cannot hold, such as 25 for an `INT (0..20)`, shows the
  program the quality `Error` in `<point>_quality` in the same scan. It showed `Good` there, beside the
  variable's old value, after every reading.
