### Fixed

- OSCAT's `RTC_MS`, which `RTC_2` and the OSCAT OOP library's `RtcClock` use, added at most one second each time it
  was called, as upstream OSCAT does. In a task slower than once a second its clock fell behind, and its millisecond
  count grew until it overflowed, which faulted the program. It now adds every whole second that has passed since its
  last call, and new tests prove that it keeps time when called every 10 s and every minute.
