### Fixed

- The STM32U5A9 claims its GPIO lines only once it has checked and loaded its program. Before, a program that the chip
  refused, such as one of an earlier release after a firmware update, left its outputs at their `initial` levels with
  no program behind them.
