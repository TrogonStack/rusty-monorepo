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

Servers that use OAuth must already be signed in, because the gateway never
opens a browser:

```sh
trg mcp auth login --server linear
```

A server that is signed out is answered with a 502 whose JSON-RPC error names
that command.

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
  refuses, or has no OAuth to refresh, the host gets a 502 and never the
  upstream's 401 or `WWW-Authenticate`, which would send it into an OAuth flow
  against the gateway.

Request bodies are held in memory (up to 16 MiB) so a rejected request can be
retried. Responses, JSON or event streams, are passed along as they arrive.
