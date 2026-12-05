### Fixed

- The browser IDE's **Deploy** now deploys. The IDE server builds the project for the connected
  runtime's CPU, has the runtime check the deployment (`POST /api/deploy/check`), stops the
  runtime's program, installs the new program and starts it cold, and the task panel shows each
  step. It deploys the image that its build wrote for the runtime's target, never one that a Build
  started meanwhile wrote for this computer or another target. A deployment that the runtime refuses
  when it checks it, such as an unsigned program under a signature policy, ends with the refusal
  while the program keeps running; a runtime of an earlier release, which has no check, is named so
  in the task's output. The task waits at most 10 seconds for the program to stop and for the new
  one to run, however slowly the runtime answers. A project that has an HMI (`hmi/screen.toml`)
  deploys its pages with the program: the runtime checks them against the new program before
  anything is stopped and activates them with it. For a project without an HMI of its own, a
  program that breaks bindings of the runtime's HMI is refused with each binding listed, and the IDE
  offers **Deploy Anyway**, which deploys it to the same runtime with those bindings accepted. A
  runtime of an earlier release, which cannot check the pages, gets the program without them. One
  deployment runs at a time: while one runs, another is refused with the running task's number.
  Before, the browser sent the project's sources without a program, so a running runtime refused
  every deployment and a stopped one started its old program again. A refused deployment now starts
  the program that ran before again with a warm restart. The deployment is decided in Rust behind
  `POST /api/ide/deploy` (specification 11, "Unified Web IDE deploy contract"). A runtime whose stop
  would end its process is not stopped, and a stop or a deployment that the runtime does not answer
  ends the task with the state the runtime then reports, without starting anything again.
- The browser IDE's requests to a runtime on another computer, through the Online panel and Deploy,
  are no longer refused with `missing Origin header`: the IDE server names that runtime in `Host`
  and `Origin`.

### Removed

- The web route `POST /api/deploy/proxy`, through which the browser IDE forwarded a deployment to
  another runtime. The IDE server now sends the deployment itself.
