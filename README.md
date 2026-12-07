# MeshPilot

MeshPilot is a free, modular desktop AI aggregator for Nobara, CachyOS, and other Linux systems. It runs locally, uses SQLite in WAL mode, and serves a Svelte frontend from FastAPI.

## Current capabilities (Phase 8)

- Persistent chats and messages in SQLite WAL mode, with automatic short titles
- Provider priority and failover: Arena → Google AI Studio → Groq → OpenRouter free models → optional Ollama/custom endpoints → local Qwen3
- A selected model chooses the first provider without disabling fallback
- Streaming chat with cancellation, regeneration, editing, model selection, provider health and manual retry
- Provider credentials stored exclusively in the operating system keyring; non-secret endpoint settings are stored in SQLite
- Managed local LMArenaBridge discovery/start/stop; an unverified upstream CLI is not executed
- Lazy-loaded GGUF inference through llama.cpp with automatic CUDA layer offload when available, CPU fallback, idle unload, Hugging Face/ModelScope catalog search, hash-verified downloads, and user-selected GGUF upload with SSE progress
- Optional SearXNG web search with SQLite caching, source citations, and an explicit per-turn toggle; retrieved snippets stay in user-role context and are treated as untrusted
- Local document RAG for PDF, DOCX, TXT, Markdown, and HTML; hybrid SQLite-vec/CPU MiniLM plus BM25 retrieval with lexical-only fallback
- Documents are indexed into local SQLite chunks; originals are not retained, and excerpts enter prompts only as untrusted user-turn context
- Explicit local cross-chat memory: add, edit, and delete up to 100 user-managed facts, then opt in per chat turn to retrieve relevant facts as untrusted user-turn context
- Markdown rendering with sanitized HTML and code-copy/highlighting controls
- Native Linux desktop window with system-tray hide/show/quit controls (`meshpilot --desktop`); browser mode remains available
- CLI commands: `meshpilot setup` and `meshpilot doctor`

No API key, paid provider, local model, or model download is required to start MeshPilot.

## Requirements

- Nobara (Fedora-based) or CachyOS / Arch Linux
- Python 3.11+
- Node.js 20+
- Docker and Docker Compose only if you choose to host SearXNG locally (optional)

## Install on Nobara

Download and inspect the installer, then run it. It offers to install missing DNF packages, creates or refreshes an isolated Python environment, builds the UI, and does not configure API keys or download AI models automatically. Rerunning it updates a clean existing checkout without replacing user data.

```bash
curl -fL -o install-nobara.sh https://raw.githubusercontent.com/Knox1986X/MeshPilot/arena/56768f82-meshpilot/scripts/install-nobara.sh
less install-nobara.sh
bash install-nobara.sh
```

After installation, launch **MeshPilot** from the desktop application menu or run `meshpilot --desktop`. The native window hides to the system tray when closed; use the tray menu to reopen it or quit the app. `meshpilot` without `--desktop` remains available as a browser-based fallback. On GNOME, a tray/AppIndicator extension may be needed for the tray icon to be visible.

Run `meshpilot setup` if `~/.local/bin` is on your `PATH`, or use `~/.local/share/meshpilot/source/.venv/bin/meshpilot setup`. Then run `meshpilot doctor`. Provider credentials remain optional and are stored only in the desktop OS keyring.

## Install on CachyOS

```bash
sudo pacman -S python python-pip git nodejs npm gtk3 webkit2gtk-4.1 python-gobject libayatana-appindicator-gtk3
# Optional, only when self-hosting SearXNG:
# sudo pacman -S docker docker-compose && sudo systemctl enable --now docker
git clone <repo> && cd meshpilot
python -m venv .venv && source .venv/bin/activate
pip install -e ".[desktop,dev]"
cd ui && npm install && npm run build && cd ..
meshpilot setup
meshpilot doctor
meshpilot --desktop
```

`meshpilot setup` interactively saves provider keys in the OS keyring. `meshpilot doctor` checks keyring access, configured provider APIs, Docker, and whether port 8420 is available. `meshpilot --desktop` runs the native window and system tray; `meshpilot` starts the same local API in browser mode at `http://localhost:8420`.

The SQLite database is stored at `~/.local/share/meshpilot/meshpilot.db` (or at the path specified by `MESHPILOT_DB`). The built UI is served by FastAPI; `cd ui && npm run dev` starts Vite for frontend development and proxies `/api` requests to the backend.

The local model is opt-in: choose **Download Qwen3 GGUF** or upload a `.gguf` file from Settings. Downloads are never automatic. The Nobara installer installs the lightweight `local-inference` extra. If it finds both an NVIDIA GPU and the CUDA toolkit (`nvidia-smi` and `nvcc`), it builds `llama-cpp-python` with CUDA and MeshPilot offloads all model layers automatically; if GPU loading fails, inference falls back to CPU. Without the toolkit it builds/uses the CPU backend and reports that status in Settings. Model files are stored under `~/.local/share/meshpilot/models/`. For CPU-only manual installs, use `pip install -e ".[desktop,local-inference]"`; for an NVIDIA CUDA build, install the CUDA toolkit first, then run `CMAKE_ARGS="-DGGML_CUDA=on -DCMAKE_CUDA_ARCHITECTURES=75" pip install --force-reinstall llama-cpp-python` before installing MeshPilot. Architecture 75 is appropriate for a GTX 1660 Ti; omit the architecture flag for other GPUs if unsure. The optional `local` extra additionally installs sentence-transformers for semantic document retrieval. Ollama and custom endpoints remain optional OpenAI-compatible providers.

Web search is also opt-in. Run your own SearXNG instance (optionally with Docker), enable the JSON output format in its SearXNG settings, set its base URL in **Settings → Provider endpoints**, then enable **Web search** for individual chat turns. Search results are cached locally for 15 minutes, attached as untrusted user-turn context, and their source links are retained with the assistant response. MeshPilot does not fetch result pages or issue searches unless requested.

For document RAG, add files from **Settings → Local document knowledge base** (PDF, DOCX, TXT, Markdown, or HTML; 15 MiB maximum per file). Indexed chunks and citations are stored in SQLite; uploaded originals are discarded. Enable **Documents** per chat turn to retrieve local context. Retrieval always has a CPU-friendly BM25 path; semantic vectors use `sentence-transformers/all-MiniLM-L6-v2` only when the model is already present in the local Hugging Face cache. The optional `[local]` extra does not trigger a model download, and no CUDA runtime is used.

For cross-chat memory, add facts you choose under **Settings → Cross-chat memory**. Facts are stored only in SQLite, never inferred or added automatically, and API keys/credentials are rejected. Enable **Memory** for an individual chat turn to include only relevant facts. Memory context is marked untrusted and added to the user turn, never the system prompt; facts can be edited or deleted at any time.

## Development checks

```bash
MESHPILOT_DB=/tmp/meshpilot-tests.db pytest -q
cd ui && npm run build
```
