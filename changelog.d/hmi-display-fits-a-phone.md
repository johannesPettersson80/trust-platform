### Added

- The runtime display fits a phone (specification 39 §4 items 5 and 11). A window below 600 pixels
  wide or below 480 pixels high, a phone held upright or sideways, folds the side bar and the tabs
  into a **Menu** button at the start of the top bar, which opens a drawer over the page with the
  pages, the clock, the language, the day or night button and the user. The page has the full width
  of the screen, a margin of 16 pixels and scrolls vertically only: nothing scrolls sideways, neither the
  page nor a block. Tables, trends, event logs, alarm lists, texts, panels and groups are as wide as
  the screen less the margins and keep their text size; a panel or group without an arrangement lets
  its objects flow in rows; a control stays at least 44 pixels high, gets narrower only and wraps its
  label instead of cutting it; the process graphic scales as a whole, and every touch target in it
  keeps a touch area of 44 × 44 pixels, a press going to the nearer drawing where areas overlap.
  The alarm list has rows of two lines with a 44 × 44 pixel **Acknowledge** button, and its tabs, filters and page
  buttons have touch areas 44 pixels high. The top bar keeps its title, a
  shorter alarm counter and **Silence** in its row, with the SIMULATION badge and the newest alarm
  in rows under it. Popups, equipment panels and dialogs are no wider or higher than the screen less
  a margin, with their buttons at 44 pixels. The new word "Menu" is translated in the display's
  eleven languages. From 600 pixels wide and 480 pixels high on the display is unchanged.
- The HMI Builder's **Screen size** menu previews **Phone portrait 390 × 844** and **Phone landscape
  844 × 390**, laid out as the phone display lays them out. The HMI agent's review of a viewport
  below 600 × 480 pixels uses the same layout and the same touch areas.

### Fixed

- A popup or equipment panel that the browser window is too short for, such as the equipment panel
  on a phone held sideways (390 pixels high), no longer leaves the screen with its title and
  **Close** button out of reach. It keeps its size, scrolls under its header and stays within the
  window less a margin.
