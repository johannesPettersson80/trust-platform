### Security

- `/api/control/proxy` and the Web IDE's deployment to another runtime take only a runtime's web origin as
  target; one with a path, query, fragment or user-info is refused with 400 `invalid target`.
