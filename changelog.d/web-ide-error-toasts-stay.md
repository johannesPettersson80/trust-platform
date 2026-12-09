### Fixed

- In the Web IDE, an error message stays on screen for 15 seconds, as in VS Code, so that the
  reason of a refused save or action can be read. Before, every message went after 3.5 seconds,
  also a refusal's reason of two lines, and the IDE kept no other copy of it. No message goes while
  the pointer is over it, and its new close button (×) closes it at once (specification 11, Unified
  Web IDE shell contract).
