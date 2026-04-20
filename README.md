# mcp-cli

Wrap any MCP server as shell-invocable commands. Turn stdio MCP backends into CLI tools you can pipe, script, and debug with `grep` and `jq`.

## Status

v0.5 — adds `mcp-cli init --from <source>` to bootstrap config from an existing MCP client config.

v0.4 — adds `mcp-cli completions <shell>` for bash/zsh/fish/elvish/powershell.

v0.3 — adds `mcp-cli schema <backend> <tool>` to print a tool's input schema as JSON, so agents can call tools without parsing descriptions.

v0.2 — lazy per-backend daemons. The first call to a backend spawns a detached daemon that owns the MCP child process and serves subsequent calls over a Unix socket. Daemons exit after 10 minutes of idleness. Cold call to a new backend is ~2-3s (spawn + handshake); warm calls are bounded by the upstream API.

## Getting started

### 1. Build

```
cargo build --release
cp target/release/mcp-cli ~/.local/bin/    # or anywhere on your PATH
```

### 2. File layout

mcp-cli reads and writes three locations — none of them conflict with your existing MCP client setup:

| Path | Purpose |
| --- | --- |
| `~/.config/mcp-cli/config.json` | backend definitions (your MCP servers) |
| `~/.cache/mcp-cli/<backend>.sock` | Unix socket per warm backend daemon |
| `~/.cache/mcp-cli/<backend>.pid` | pid file per warm backend daemon |

Override the config path with `--config /path/to/config.json` on any subcommand.

### 3. Bootstrap from an existing MCP client config

If you already have MCP servers wired into an MCP-aware tool, `mcp-cli init` ports them over in one step:

```
mcp-cli init --from ~/path/to/existing-mcp-config.json --keep some-server
```

- `--from` points at any JSON file with a top-level `mcpServers` block.
- `--keep name1,name2` leaves those entries in the source config — use this for servers that must stay natively wired (e.g., servers that rely on framework-level namespace injection and need a direct MCP connection).
- Everything else is translated into `~/.config/mcp-cli/config.json`.
- The source file is **never modified** — init prints the list of keys for you to remove from the source by hand.
- `--dry-run` previews the plan without writing. `--force` overwrites existing backends in the destination.

Example output:

```
Source: /path/to/existing-mcp-config.json
Dest:   /Users/you/.config/mcp-cli/config.json

Kept in source (1):
  = some-server

Moving to mcp-cli (15):
  + slack
  + wiki
  + support
  ...

Wrote 15 backends to /Users/you/.config/mcp-cli/config.json

Next step — remove these keys from /path/to/existing-mcp-config.json:
  mcpServers:
    - slack
    - wiki
    ...
```

### 4. Starting from scratch

If you don't have an existing config, write one by hand (see `mcp-cli.config.example.json`):

```json
{
  "backends": {
    "github": { "command": "npx", "args": ["-y", "@modelcontextprotocol/server-github"] },
    "slack":  { "command": "slack-mcp-server" }
  }
}
```

### 5. First call

```
mcp-cli list                                    # discover all backends + tools
mcp-cli schema github create_issue              # input schema as JSON
mcp-cli call github create_issue --args '{"owner":"...","repo":"...","title":"..."}'
```

The first call to a backend spawns a daemon (~2-3 s). Subsequent calls in the next 10 minutes use the warm daemon (~100 ms + upstream API time).

## Usage

```
mcp-cli list                                    # all backends + tools
mcp-cli list --json                             # machine-readable
mcp-cli call <backend> <tool> --args '{...}'
mcp-cli schema <backend> <tool>                 # input schema as JSON
mcp-cli status                                  # which backend daemons are running
mcp-cli stop <backend>                          # shut down one daemon
mcp-cli stop --all                              # shut down every daemon
mcp-cli completions zsh                         # emit shell completion script
mcp-cli init --from <source>                    # bootstrap config from an MCP client
```

`--args` takes JSON. Example with `jq`:

```
mcp-cli call github get_issue --args '{"owner":"o","repo":"r","issue_number":1}' | jq '.content[0].text'
```

### Shell completions

```
# zsh
mcp-cli completions zsh > ~/.zsh/completions/_mcp-cli
# then make sure that dir is on your fpath before compinit

# bash
mcp-cli completions bash > ~/.local/share/bash-completion/completions/mcp-cli

# fish
mcp-cli completions fish > ~/.config/fish/completions/mcp-cli.fish
```

## How daemons work

The first call to a backend spawns `mcp-cli daemon <backend>` in a detached process group. The daemon:

- Binds a Unix socket at `~/.cache/mcp-cli/<backend>.sock` and writes a pid file alongside.
- Opens the MCP child over stdio and completes the `initialize` handshake.
- Serves newline-delimited JSON ops (`ping`, `list`, `call`, `shutdown`) on the socket.
- Resets an idle timer on each request and exits after 10 minutes without traffic.
- Handles SIGTERM/SIGINT for clean shutdown; always removes its socket and pid file on exit.

The CLI tries to connect to the existing socket first; if the connect fails, it spawns a daemon and retries. Nothing to start manually.

## Roadmap

- HTTP / SSE transport — for hosted (non-stdio) MCP servers. Deferred until a concrete use case appears.

## License

MIT
