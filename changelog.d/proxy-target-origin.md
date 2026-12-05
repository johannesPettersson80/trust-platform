### Security

- `/api/control/proxy` and the Web IDE's deployment to another runtime take only that runtime's
  web origin as their target, `host:port` or an `http://` or `https://` URL of a host and a port. A
  target with a path, a query, a fragment or user-info is refused with 400 and `invalid target`, and
  nothing is sent: each forwarded request reaches only the route it names (specification 11,
  "Unified Web IDE deploy contract").
