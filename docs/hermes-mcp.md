# Connect Temp Folder Manager to Hermes Agent (Windows)

This guide wires the built-in Temp Folder Manager MCP server into [Nous Research Hermes Agent](https://github.com/NousResearch/hermes-agent) on Windows.

Config shape and reload behavior below follow the official Hermes MCP docs:

- [MCP (Model Context Protocol)](https://hermesagent.com/docs/user-guide/features/mcp)
- [MCP Config Reference](https://hermesagent.com/docs/reference/mcp-config-reference)
- Source mirror: [NousResearch/hermes-agent `mcp-config-reference.md`](https://github.com/NousResearch/hermes-agent/blob/main/apps/docs/content/en/reference/mcp-config-reference.md)

Hermes home directory (from `hermes_constants.py` `_platform_default_hermes_home`):

- Windows: `%LOCALAPPDATA%\hermes` (falls back to `%USERPROFILE%\AppData\Local\hermes` if `LOCALAPPDATA` is unset)
- Linux and macOS: `~/.hermes`
- Override either with the `HERMES_HOME` environment variable

## 1. Run Temp Folder Manager with MCP

1. Copy `.env.example` to `.env` in the project folder (or use `settings.config`).
2. Set MCP values. Example for a local, token-protected listener:

```env
MCP_ENABLED=true
MCP_HOST=127.0.0.1
MCP_PORT=8788
MCP_AUTH=token
MCP_TOKEN=replace-with-a-long-secret
```

`MCP_TOKEN` must be at least 16 characters when `MCP_AUTH=token`.

3. Start the app:

```powershell
cargo run
```

Or run your release binary from the folder that holds `.env`.

4. Confirm the log shows a line like:

```text
MCP server listening on http://127.0.0.1:8788/mcp (auth=token)
```

If the token is missing, the web UI still starts and the log explains that MCP did not start.

## 2. Edit Hermes `config.yaml`

Hermes reads MCP servers from `mcp_servers` in `config.yaml` under the Hermes home directory.

On Windows (unless `HERMES_HOME` is set):

```text
%LOCALAPPDATA%\hermes\config.yaml
```

For example: `C:\Users\YourName\AppData\Local\hermes\config.yaml`.

On Linux and macOS the same file is `~/.hermes/config.yaml`. If you set `HERMES_HOME`, use that folder instead for both `config.yaml` and `.env`.

### Token mode (recommended)

```yaml
mcp_servers:
  temp_folder:
    url: "http://127.0.0.1:8788/mcp"
    headers:
      Authorization: "Bearer replace-with-a-long-secret"
```

Keep the token out of the YAML if you prefer. Hermes resolves `${VAR}` and `${env:VAR}` from the agent environment / Hermes home `.env`:

```yaml
mcp_servers:
  temp_folder:
    url: "http://127.0.0.1:8788/mcp"
    headers:
      Authorization: "Bearer ${TEMP_FOLDER_MCP_TOKEN}"
```

Then put `TEMP_FOLDER_MCP_TOKEN=replace-with-a-long-secret` in `%LOCALAPPDATA%\hermes\.env` on Windows (or `~/.hermes/.env` on Linux/macOS, or `$HERMES_HOME\.env` when `HERMES_HOME` is set).

### No authentication

Only for a loopback listener you trust:

```env
MCP_AUTH=none
```

```yaml
mcp_servers:
  temp_folder:
    url: "http://127.0.0.1:8788/mcp"
```

Do not use `MCP_AUTH=none` with a non-loopback `MCP_HOST` unless you understand that anyone who can reach the port can list, download, upload, delete, open, and reveal files in the managed folder.

## 3. Optional: add from the Hermes CLI

With Temp Folder Manager already running, you can also register the server with:

```powershell
hermes mcp add temp_folder --url http://127.0.0.1:8788/mcp
```

When Hermes asks about authentication, supply the same Bearer token you set in `MCP_TOKEN`. The CLI stores a `${VAR}` reference in `config.yaml` and the secret in the Hermes home `.env` (`%LOCALAPPDATA%\hermes\.env` on Windows) when you use that flow.

## 4. Reload or verify

1. Confirm the server is configured:

```powershell
hermes mcp list
```

You should see `temp_folder` listed with the HTTP URL and enabled status.

2. With Temp Folder Manager running, test the connection (lists discovered tools; exit `0` on success):

```powershell
hermes mcp test temp_folder
```

3. Start a new Hermes session (`hermes chat`), or in an existing session run `/reload mcp` so Hermes reconnects and rediscovers tools.

4. Ask Hermes which MCP tools are available, or try: "Use the temp_folder MCP tools to list files in my temp folder." Confirm tools such as `list_files`, `download_file`, `upload_file`, `delete_file`, `open_file`, and `reveal_file` appear.

Hermes registers remote tools from this server under names derived from the server and tool.

## 5. Notes for Windows

- `open_file` and `reveal_file` run on the machine hosting Temp Folder Manager, not inside Hermes alone. Keep the app running on the same PC where you want Explorer and default apps to open.
- If Hermes and the app run on different machines, point `url` at a reachable host, set a strong `MCP_TOKEN`, and avoid `MCP_AUTH=none`.
- Streamable HTTP is the default Hermes transport for `url` servers. You do not need `transport: sse` for this app.

## Sources

Official Hermes documentation and code used for this guide:

1. https://hermesagent.com/docs/user-guide/features/mcp
2. https://hermesagent.com/docs/reference/mcp-config-reference
3. https://github.com/NousResearch/hermes-agent/blob/main/apps/docs/content/en/reference/mcp-config-reference.md
4. Windows Hermes home: `hermes_constants.py` `_platform_default_hermes_home` in [NousResearch/hermes-agent](https://github.com/NousResearch/hermes-agent)
