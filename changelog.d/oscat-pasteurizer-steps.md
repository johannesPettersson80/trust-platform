### Fixed

- OSCAT example `pasteurizer_quality_chain` forwards product only when the temperature has held and the flow
  has stayed at most the limit that gives the hold time (200 l/min for milk, 150 l/min for cream) for the
  whole hold, and diverts at once otherwise. It checked the flow the wrong way round, so under-held product
  went forward.
