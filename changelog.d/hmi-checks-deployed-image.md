### Fixed

- A program deployment through the runtime's `POST /api/deploy` checks the active HMI's bindings
  against the program image it brings, which is the program that will run. Before, it compiled
  only the source files that came with it: a deployment of an image alone was not checked, so the
  bindings it broke showed as "not in running program" only afterwards, and a deployment whose
  sources use a library was refused because they did not compile alone. An updated HMI bundle
  that comes without a new image is checked against the running program; before, it was checked
  against the sources that came with it or, without sources, not at all.
- A program deployment through `POST /api/deploy` is refused only for the HMI bindings that the
  new program breaks, those that the running program takes. A problem the active HMI has
  already, such as a binding of a variable the running program lacks or a remote value whose
  owning runtime has not declared it lately, no longer refuses it, and the refusal lists only
  the bindings the program breaks. An active HMI that cannot be read refuses the deployment,
  since its bindings cannot be checked.
