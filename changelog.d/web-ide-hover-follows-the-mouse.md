### Fixed

- In the Web IDE, resting the mouse on a word shows that word's hover and leaves the keyboard in
  the editor. A moment after the mouse came to rest, the IDE ran Show Hover, which shows the hover
  at the text cursor: a hover still waiting for the runtime's answer was replaced by the text
  cursor's, or by none on an empty line, and a hover that had appeared took the keyboard, so that
  the next keys did not reach the editor. Show Hover (`Ctrl+K Ctrl+I`) still shows the hover at the
  text cursor (specification 11, 6.8.1e).
