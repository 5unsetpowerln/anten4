# anten4

A personal news reader. The server collects RSS and Atom feeds into one list
paged by week, storing an article found in several feeds once and marking it
with each feed in that feed's color. Hacker News job posts, which its feed does
not mark, are looked up in the Hacker News API and labeled as ads. The server
extracts each article as Markdown and uses Claude Code (your logged-in
subscription, not the API) to:

- translate the article into Japanese and summarize it in Japanese, on first open,
  each polished with [yomiyasu](https://github.com/nanaism/yomiyasu) before it is saved;
- chat about the article in a Claude Code session of its own, which can search
  the web and run code to verify what the article claims.

Each article has its own directory on the server (`<data_dir>/articles/<id>/`)
holding `original.md`, `translation.md`, `summary.md` and a `CLAUDE.md` that
describes the article. That directory is the working directory of the article's
Claude Code session, so you can continue the same conversation in a terminal
with the command shown in the chat panel (`cd <dir> && claude --resume <id>`).

There is no authentication. Run it only on a trusted network (LAN, Tailscale):
anyone who reaches it can make Claude Code run commands on the server.

## Layout

| Path | What |
|---|---|
| `server/` | Rust (axum): API, feed collector, claude runner; serves the built client |
| `web/` | SvelteKit single-page client (Svelte 5, Bits UI, plain CSS) |
| `anten4.example.toml` | Every configuration key, documented |

## Requirements

- Rust (cargo)
- Node.js for building the client, pinned in `mise.toml` (`mise install`)
- The `claude` CLI, logged in (`claude` once interactively). `ANTHROPIC_API_KEY`
  is removed from its environment, so the subscription is always used.
- The yomiyasu plugin for Claude Code, and Python 3 for its check scripts. Set
  `claude.yomiyasu_skill_dir` to the skill inside its marketplace clone,
  `~/.claude/plugins/marketplaces/yomiyasu/skills/yomiyasu`, which keeps its
  path when the plugin is updated.

## Build and run

```sh
(cd web && mise exec -- npm ci && mise exec -- npm run build)
(cd server && cargo build --release)
cp anten4.example.toml anten4.toml   # then edit paths, listen address and feeds (name, url, color)
server/target/release/anten4 anten4.toml
```

The server collects all feeds right after it starts and then every
`poll_interval_minutes`.

### As a systemd user service

`~/.config/systemd/user/anten4.service`:

```ini
[Unit]
Description=anten4 personal news reader
After=network-online.target

[Service]
ExecStart=/path/to/anten4/server/target/release/anten4 /path/to/anten4.toml
Restart=on-failure
RestartSec=10
Environment=PATH=/home/me/.local/bin:/usr/local/bin:/usr/bin:/bin

[Install]
WantedBy=default.target
```

```sh
systemctl --user daemon-reload
systemctl --user enable --now anten4.service
loginctl enable-linger "$USER"   # keep it running while you are logged out
```

## How Claude Code is used

| Task | Invocation (always `claude -p --output-format stream-json`) |
|---|---|
| Translation, summary: draft | `--safe-mode --tools "" --no-session-persistence --model <generation_model>`: no tools, because the article is untrusted input |
| Translation, summary: polish | `--safe-mode --no-session-persistence --model <generation_model> --permission-mode acceptEdits --permission-prompts none --tools Read,Write,Edit,Bash --allowedTools Read "Bash(python3 <skill>/scripts/yomiyasu_lint.py *)" "Bash(python3 <skill>/scripts/yomiyasu_check.py *)"` in `<article dir>/yomiyasu/<kind>/` |
| Chat, first turn | `--safe-mode --permission-mode bypassPermissions --session-id <new uuid> --append-system-prompt <article context>` |
| Chat, later turns | `--safe-mode --permission-mode bypassPermissions --resume <session id>` |

`--safe-mode` keeps your own CLAUDE.md, hooks and plugins out of these runs.
It also disables skills, so the polishing run is told to read yomiyasu's
SKILL.md and follow it. The draft is streamed while it is written; the saved
text is the polished `final.md`, and only after the server itself has run
yomiyasu's `verify` on it (with `YOMIYASU_STATE_DIR` pointing both runs at the
polishing directory's records). If verification fails, nothing is saved and the
generation can be retried.
Output is streamed to the browser with Server-Sent Events; a client that
connects late first receives everything produced so far.

## Tests

```sh
(cd server && cargo test)                                   # uses a fake claude
(cd server && cargo test --test real_claude -- --ignored)   # uses the real claude and yomiyasu
(cd web && mise exec -- npm run check && mise exec -- npm test)
(cd web && mise exec -- npx playwright install chromium)    # once
(cd web && mise exec -- npm run build && mise exec -- npm run test:e2e)
```

The end-to-end tests start a mock news site and the real server with the fake
claude, and drive the built client in Chromium at desktop and 360 px widths.
