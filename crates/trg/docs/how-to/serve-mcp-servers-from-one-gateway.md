# Serve your MCP servers from one local gateway

`trg mcp proxy` is started by the host, once per server per session. A host that
keeps many threads loaded keeps many idle proxies, each one a process holding
its own connection and token state. `trg mcp serve` replaces them with one
process on `127.0.0.1`. Hosts reach each server at `/mcp/<server>` over plain
HTTP, and the gateway relays the request to that server's `url` with its
headers and OAuth token attached.

`trg mcp proxy` is unchanged; use whichever fits the host.

## 1. Configure the gateway

```toml
[mcp.serve]
listen = "127.0.0.1:7878"

[mcp.servers.linear]
url = "https://mcp.linear.app/mcp"
```

- `listen` must be a loopback address. Anything else is refused when the config
  is read. `--listen` on the command line overrides it.

A gateway with no `token` relays for any local process that passes the `Host`
and `Origin` checks. Those processes already run as you and can read the same
credentials the gateway holds, so on a machine with one user the loopback bind
is the boundary. Loopback is shared by every account on the machine, so when
other people log in to it, set a `token` that hosts must present:

```toml
[mcp.serve]
listen = "127.0.0.1:7878"
token = { env = "TRG_GATEWAY_TOKEN" }
```

`token` is read from an environment variable or a secrets backend, the same way
a server's `vars` are. A token written into the file is refused.

Sign in to servers that use OAuth, either ahead of time:

```sh
trg mcp auth login --server linear
```

or from the host when it asks. See
[Sign in from the host](#sign-in-from-the-host).

## 2. Run it

```sh
trg mcp serve
```

It stops on SIGINT or SIGTERM after letting in-flight requests finish.

To keep it running as a macOS LaunchAgent:

```sh
trg mcp serve install
trg mcp serve status
trg mcp serve uninstall
```

`install` records the absolute path of the running `trg` and of the config
file, and copies any `OTEL_*` variables from the shell that ran it. When a
`token` is configured, the agent must be able to read it: use a secrets backend
for `token` rather than an environment variable when installing. `PATH` is
copied too, so
secrets backends that call a CLI such as `op` or `gcloud` are found. The plist
holds those values and is readable by its owner only. If loading the job fails
after the file is written, the error says so; run `install` again or
`trg mcp serve uninstall`. Logs go to
`~/Library/Logs/trg/`. Run `install` again after upgrading `trg` or moving the
config.

`status` calls `GET /-/readiness?verbose`, prints each check, and fails when
the gateway is not ready or something else answers on its port. The gateway
answers the platform's probe paths on its one port, over HTTP/1.1 and HTTP/2
without TLS, with no token and status only:

- `/-/readiness` returns 200 `ok`, and 503 `not ready` as soon as shutdown
  begins. It reads state held in the process and never calls a server.
- `/-/liveness` returns 200 `ok` until the process exits.
- Add `?verbose` to either path for one `name pass|fail` line per check:
  `serving` for readiness, `process` for liveness.

On SIGINT or SIGTERM the gateway keeps its port open: probes keep answering,
new requests to `/mcp/<server>` get 503, and open streams have five seconds to
finish before the gateway exits.

Any other path under `/-/` is 404. Servers are fixed when the gateway starts;
add one, then restart.

## Credentials and the running gateway

When a server's credentials fail (the refresh is refused, or the retried request
is still rejected), the gateway forgets them, so the next request reads the
credential store again. `trg mcp auth login --server <name>` therefore takes
effect on the next request after a failure, without a restart.

`trg mcp auth logout` does not revoke a token the running gateway already holds
in memory. Restart the gateway after logging out, for example with
`launchctl kickstart -k gui/$(id -u)/com.trogonstack.trg.mcp-serve`.

## 3. Point a host at it

Codex, in `~/.codex/config.toml`:

```toml trg-example=skip
[mcp_servers.linear]
url = "http://127.0.0.1:7878/mcp/linear"
```

Claude Code, in `.mcp.json`:

```json
{
  "mcpServers": {
    "linear": {
      "type": "http",
      "url": "http://127.0.0.1:7878/mcp/linear"
    }
  }
}
```

When the gateway has a `token`, each host must send it. Codex reads it from an
environment variable with `bearer_token_env_var = "TRG_GATEWAY_TOKEN"`. Claude
Code takes `"headers": { "Authorization": "Bearer ${TRG_GATEWAY_TOKEN}" }`, or,
when the token should not live in an environment variable, a helper that prints
the headers:

```json
{
  "mcpServers": {
    "linear": {
      "type": "http",
      "url": "http://127.0.0.1:7878/mcp/linear",
      "headersHelper": "~/.config/trg/gateway-headers.sh"
    }
  }
}
```

The helper is a script of yours that prints a JSON object of headers, such as
`{"Authorization": "Bearer <token>"}`, with the token read from the same
place the gateway reads it.

## Sign in from the host

A server that needs a login is answered with a 401 whose JSON-RPC error names
`trg mcp auth login`, and whose `WWW-Authenticate` header lets the host run the
login itself. In Claude Code, open `/mcp`, choose the server and authenticate.
The gateway shows a page asking you to continue, sends the browser to the
server's provider, stores the credential where `trg mcp auth login` stores it,
and returns you to the host.

The host never receives the provider's tokens. The token it is given is random
and grants nothing, so it keeps working, or is ignored, across a gateway
restart.

When the gateway has a `token`, sign in with `trg mcp auth login`. Claude Code
does not offer to authenticate a server that has an `Authorization` header
configured. A host that does is asked for the gateway token on the sign-in
page, and must keep sending that token afterwards.

The gateway serves these for each server:

| Path | Purpose |
|---|---|
| `/.well-known/oauth-protected-resource/mcp/<server>` | Protected resource metadata (RFC 9728) |
| `/.well-known/oauth-authorization-server/mcp/<server>` | Authorization server metadata (RFC 8414) |
| `/mcp/<server>/oauth/register` | Dynamic client registration (RFC 7591) |
| `/mcp/<server>/oauth/authorize` | The page that asks you to continue |
| `/mcp/<server>/oauth/consent` | Where that page's button posts |
| `/mcp/<server>/oauth/callback` | Where the provider returns the browser |
| `/mcp/<server>/oauth/token` | Code for gateway token |

## What the gateway checks

- It binds to loopback only.
- When a `token` is configured, every `/mcp` request needs
  `Authorization: Bearer <token>`. The token is compared in constant time. A
  host's `Authorization` header is never forwarded upstream.
- `Host` must be a loopback name, and `Origin`, when present, must be too. This
  stops a web page from reaching the gateway through the browser, including by
  DNS rebinding.
- An unknown server is a 404.
- An upstream 401 is refreshed once and retried once. If the server still
  refuses, or has no OAuth to refresh, the upstream's 401 and
  `WWW-Authenticate` never reach the host. A server that needs a login gets the
  gateway's own 401 challenge; any other failure is a 502.
- A host can register only `http` redirect addresses on this machine, which
  must match exactly, and must use PKCE with S256. Codes are single use and
  expire after a minute.
- A registered client whose sign-in request is otherwise wrong is told so at its
  redirect address. An unregistered client or address gets an error page and no
  redirect.
- Everything relayed from a server carries `Content-Security-Policy: sandbox`
  and `X-Content-Type-Options: nosniff` in place of the server's own values, so
  a page it serves cannot run scripts on the gateway's address.
- A login starts only from the sign-in page's own button, so a web page that
  sends your browser to the gateway cannot start or finish one.

Request bodies are held in memory (up to 16 MiB) so a rejected request can be
retried. Responses, JSON or event streams, are passed along as they arrive.
