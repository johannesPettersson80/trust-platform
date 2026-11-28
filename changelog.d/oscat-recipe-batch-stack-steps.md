### Fixed

- The OSCAT example `recipe_batch_stack` pushed the same two recipes in every scan, and its OOP program emptied its
  stack in each. Both now run a recipe override stack: an override, on its button's rising edge, keeps the active
  recipe on the stack and activates the override; a rollback returns to the recipe kept last, does nothing when no
  override is left, and a seventeenth override is refused and reported. New multi-cycle tests lay two overrides,
  roll them back, and fill the stack.

### Changed

- The OSCAT example `recipe_batch_stack` walks through both of its projects step by step, with the output of real
  test runs. The two short READMEs of its projects are gone.
