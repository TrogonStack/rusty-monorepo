# MCP tool search and invocation

Both commands use the endpoints, headers, and credentials in the selected [trg configuration](config.md). An OAuth server needs an existing grant. Sign in with `trg mcp auth login --server NAME` when needed.

## Search

```sh
trg mcp search --query weather
trg mcp search --query weather --input-schema --output-format json
```

Search matches a case-insensitive substring of the tool name or description across configured servers and follows each inventory's pagination. Use `--query ""` to list every tool. The result is sorted by server and tool name. The JSON form is an array with `server`, `name`, and nullable `description`. The `--input-schema` flag adds `inputSchema`.

A complete search exits successfully, including when nothing matches. If a server cannot be searched, stdout retains the available matches, stderr identifies the failed server, and the command exits with status 1.

## Call

```sh
printf '%s\n' '{"city":"Boston"}' | trg mcp call --server weather --tool forecast
```

Use the configured server name and exact tool name returned by search. Supply one JSON object on stdin. For a tool with no arguments use `{}`. Stdout carries one MCP result document, preserving content blocks and structured output. When the server returns `isError: true`, stdout still carries that result and the command exits with status 1. Invalid input, failed connections, and protocol errors produce a diagnostic on stderr and exit with status 1.
