# MeshPilot

MeshPilot is a free, modular desktop AI aggregator for CachyOS and other Linux systems. It runs locally, uses SQLite in WAL mode, and serves a Svelte frontend from FastAPI.

## Current capabilities (Phase 3 — MVP)

- Persistent chats and messages in SQLite, with automatic short titles
- Google AI Studio → Groq provider failover with retry and health tracking
- Streaming chat with cancellation, model selection, regeneration, and edit/resend
- Provider credentials stored exclusively in the operating system keyring
- Markdown rendering with sanitized HTML and code-copy/highlighting controls
- CLI commands: `meshpilot setup` and `meshpilot doctor`

Web search, document RAG, local models, and cross-chat memory are planned for later phases.

## Requirements

- CachyOS / Arch Linux
- Python 3.11+
- Node.js 20+
- Docker and Docker Compose (for the planned SearXNG phase)

## Install on CachyOS

```bash
sudo pacman -S python python-pip docker docker-compose git nodejs npm
sudo systemctl enable --now docker
git clone <repo> && cd meshpilot
python -m venv .venv && source .venv/bin/activate
pip install -e ".[dev]"
cd ui && npm install && npm run build && cd ..
meshpilot setup
meshpilot doctor
meshpilot
```

`meshpilot setup` interactively saves provider keys in the OS keyring. `meshpilot doctor` checks keyring access, both configured provider APIs, Docker, and whether port 8420 is available. The `meshpilot` command starts the server at `http://localhost:8420` and opens the default browser.

The SQLite database is stored at `~/.local/share/meshpilot/meshpilot.db` (or at the path specified by `MESHPILOT_DB`). The built UI is served by FastAPI; `cd ui && npm run dev` starts Vite for frontend development and proxies `/api` requests to the backend.

## Development checks

```bash
pytest tests/test_phase_1.py tests/test_phase_2.py tests/test_phase_3.py tests/test_cli_phase_3.py
cd ui && npm run build
```
