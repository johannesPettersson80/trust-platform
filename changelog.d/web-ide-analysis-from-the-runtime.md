### Fixed

- The Web IDE of a released runtime showed no diagnostics, hover, highlights, definitions or references, and
  completion offered only the file's own words: the browser asked an analysis engine that no release carried.
  The runtime's analysis now answers, across files that no tab holds, under the project's `vendor_profile`,
  marking a writing reference `[write]`.
