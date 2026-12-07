"""FastAPI application setup and frontend serving."""

from __future__ import annotations

import logging
from contextlib import asynccontextmanager
from pathlib import Path
from typing import AsyncIterator

from fastapi import FastAPI, HTTPException
from fastapi.middleware.cors import CORSMiddleware
from fastapi.responses import FileResponse, HTMLResponse

from meshpilot.api.routes import chat, files, health, memory, models, search, settings
from meshpilot.arena.bridge import BridgeStartError, bridge_manager
from meshpilot.db.database import database
from meshpilot.llm.runtime import DEFAULT_ARENA_BASE_URL, get_provider_setting
from meshpilot.local.model import local_model_provider

UI_DIST = Path(__file__).resolve().parents[2] / "ui" / "dist"
FRONTEND_DOCUMENT_HEADERS = {
    "Cache-Control": "no-store, no-cache, must-revalidate, max-age=0",
    "Pragma": "no-cache",
    "Expires": "0",
}


@asynccontextmanager
async def lifespan(_app: FastAPI) -> AsyncIterator[None]:
    await database.initialize()
    await settings.load_runtime_provider_settings()
    if get_provider_setting("arena_base_url") == DEFAULT_ARENA_BASE_URL:
        try:
            await bridge_manager.start()
        except BridgeStartError as exc:
            logging.getLogger("meshpilot").warning("Arena bridge did not start: %s", exc)
    local_model_provider.start_idle_monitor()
    try:
        yield
    finally:
        await local_model_provider.stop_idle_monitor()
        await bridge_manager.stop()


app = FastAPI(
    title="MeshPilot",
    version="0.1.0",
    description="A local, modular AI aggregator.",
    lifespan=lifespan,
)

app.add_middleware(
    CORSMiddleware,
    allow_origin_regex=r"^https?://(localhost|127\.0\.0\.1)(:\d+)?$",
    allow_credentials=True,
    allow_methods=["*"],
    allow_headers=["*"],
)

for api_router in (chat.router, models.router, search.router, files.router, memory.router, settings.router, health.router):
    app.include_router(api_router, prefix="/api")


if UI_DIST.is_dir():
    @app.get("/{frontend_path:path}", include_in_schema=False)
    async def frontend_file(frontend_path: str) -> FileResponse:
        if frontend_path == "api" or frontend_path.startswith("api/"):
            raise HTTPException(status_code=404, detail="API endpoint not found")
        root = UI_DIST.resolve()
        candidate = (root / frontend_path).resolve() if frontend_path else root / "index.html"
        try:
            candidate.relative_to(root)
        except ValueError as exc:
            raise HTTPException(status_code=404, detail="File not found") from exc
        if candidate.is_file():
            headers = FRONTEND_DOCUMENT_HEADERS if candidate.name == "index.html" else None
            return FileResponse(candidate, headers=headers)
        index = root / "index.html"
        if not index.is_file():
            raise HTTPException(status_code=404, detail="Frontend build is incomplete")
        return FileResponse(index, headers=FRONTEND_DOCUMENT_HEADERS)
else:
    @app.get("/{frontend_path:path}", response_class=HTMLResponse, include_in_schema=False)
    async def frontend_not_built(frontend_path: str) -> HTMLResponse:
        if frontend_path == "api" or frontend_path.startswith("api/"):
            raise HTTPException(status_code=404, detail="API endpoint not found")
        return HTMLResponse(
            "<!doctype html><html><head><title>MeshPilot</title></head>"
            "<body style='background:#111827;color:#f9fafb;font:16px sans-serif;padding:3rem'>"
            "<h1>MeshPilot is running</h1><p>Build the UI with <code>cd ui &amp;&amp; npm install &amp;&amp; npm run build</code>.</p>"
            "</body></html>"
        )
