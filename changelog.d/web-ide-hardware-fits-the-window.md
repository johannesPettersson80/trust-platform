### Fixed

- In the Web IDE's Hardware tab, the communication graph fits the window: its canvas fills the tab
  down to the status bar, and the list of components scrolls within the window. Before, the canvas
  was at least 980 pixels tall and the list made the page about 1,240 pixels tall, so that in a
  window of 1280 by 800 pixels the graph's runtime node and the status bar were cut off. The
  inspector now opens beside the graph down to a window 1,161 pixels wide, and the graph is fitted
  to its canvas from the first frame, where it showed for about half a second partly outside the
  canvas (specification 11, Unified Web IDE hardware and settings interaction contract).
