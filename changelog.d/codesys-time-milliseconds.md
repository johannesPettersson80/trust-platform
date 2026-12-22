### Fixed

- Under the CODESYS profile the timers' `ET` and `TIME()` count whole milliseconds, as CODESYS's `TIME` does. They had
  counted nanoseconds, so a program that switches at `ET <= T#4999ms` and `ET >= T#5000ms` met a scan now and then in
  which neither held: a traffic light went dark for that scan.
