### Changed

- A property whose GET only returns a variable that its block inherits, such as `Position := _rPosition;` in a block
  derived from the one that declares `_rPosition`, is now read as that variable, as one over the block's own variable
  is: `ctl eval`, the debugger's name reads and HMI bindings read the variable, and write it when the property's SET
  only assigns it. Such a property named nothing before. A GET that returns a global still names nothing.
