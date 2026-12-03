### Security

- The browser setup wizard (`trust-runtime setup --mode browser`) refuses requests from other sites'
  pages (specification 22, "Browser setup admission"). With local access it admitted every request,
  so any page that the browser opened while the wizard ran could apply setup with a plain form
  post: write `runtime.toml` and `src/config.st`, remove `io.toml` and build, in a folder that the
  request named. A page that renamed itself to this computer's address could also read the
  project's path. The wizard now applies the runtime's POST admission rules to its apply route
  and, with local access, admits only requests that name this computer as `localhost` or a
  loopback address. The setup page itself works as before.
