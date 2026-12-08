### Fixed

- OSCAT's `RTC_MS`, which `RTC_2` and `RtcClock` use, adds every whole second since its last call, so a clock
  in a task slower than once a second no longer falls behind and overflows its millisecond count, which
  faulted the program.
