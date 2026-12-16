### Added

- The runtime display fits a phone (specification 39 §4 item 11). Below 600 pixels wide, the side
  bar and the tabs fold into a **Menu** button at the start of the top bar, which opens a drawer
  over the page with the pages, the clock, the language, the day or night button and the user. The
  page then has the full width of the screen. The top bar keeps its title, a shorter alarm counter
  and **Silence** in its row, with the SIMULATION badge and the newest alarm in rows under it, so
  nothing reaches past the screen's edge at 360 and 390 pixels. Popups, equipment panels and dialogs
  are no wider or higher than the screen less a margin, with their buttons at 44 pixels. At 600
  pixels and wider the display is unchanged, except for the fix below. The new word "Menu" is translated in the display's
  eleven languages.
- The HMI Builder's **Screen size** menu previews **Phone portrait 390 × 844** and **Phone landscape
  844 × 390**.

### Fixed

- A popup or equipment panel that the browser window is too short for, such as the equipment panel
  on a phone held sideways (390 pixels high), no longer leaves the screen with its title and
  **Close** button out of reach. It keeps its size, scrolls under its header and stays within the
  window less a margin.
