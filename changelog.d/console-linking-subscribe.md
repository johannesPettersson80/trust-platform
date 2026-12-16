### Fixed

- The terminal console's `/linking subscribe <topic> <variable>` adds a mesh subscription and keeps
  the runtime's others. It read the subscriptions in a form that the runtime never sends, so it saw
  none and sent the new one alone, which removed every other subscription of the running runtime.
