### Fixed

- The OSCAT example `cold_storage_plant` walks through both of its projects step by step, with the output of real
  test runs: the rooms as a composite, the compressor rack as a mediator and the alarm bus with its subscribers.
  Its OOP plant published a cluster's alarm in every scan while it lasted, so the energy tracker counted scans and
  the maintenance list filled with one work item per scan; it now publishes each alarm once. Its program set the
  plant up in every scan, which emptied the maintenance list; it now does it once. Its safe state switched one of
  the three compressors off; it now switches all three off. The classic plant alarmed only for freezer 1, and only
  with its door open and warm; it now alarms for every room with its door open or warm, as the OOP plant does. Two
  OOP tests asserted only that counts did not shrink; they now check exact counts. The two short READMEs of its
  projects are gone.
