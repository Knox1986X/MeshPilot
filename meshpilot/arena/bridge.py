"""Local LMArenaBridge process discovery and lifecycle management."""

from __future__ import annotations

import asyncio
import importlib.util
import os
import shutil
import socket
import subprocess
import sys
import time
from pathlib import Path
from typing import Any

import httpx

from meshpilot.llm.runtime import get_provider_setting


class BridgeStartError(RuntimeError):
    """Raised when an installed bridge cannot become healthy."""


class BridgeManager:
    """Discover and run LMArenaBridge bound only to the local interface."""

    def __init__(
        self,
        host: str = "127.0.0.1",
        port: int = 8419,
        startup_timeout: float = 25.0,
    ) -> None:
        self.host = host
        self.port = port
        self.startup_timeout = startup_timeout
        self._process: subprocess.Popen[bytes] | None = None
        self.log_path = self._data_directory() / "bridge.log"

    @staticmethod
    def _data_directory() -> Path:
        data_home = Path(os.environ.get("XDG_DATA_HOME", Path.home() / ".local" / "share"))
        return data_home / "meshpilot"

    def _clone_candidates(self) -> list[Path]:
        candidates: list[Path] = []
        override = os.environ.get("LMARENA_BRIDGE_DIR") or get_provider_setting("arena_bridge_path")
        if override:
            candidates.append(Path(override).expanduser())
        candidates.extend((
            self._data_directory() / "LMArenaBridge",
            Path.home() / "LMArenaBridge",
            Path.home() / "LMArena-Bridge",
        ))
        return candidates

    def _clone_root(self) -> Path | None:
        for path in self._clone_candidates():
            if (path / "src" / "main.py").is_file() or (path / "main.py").is_file():
                return path.resolve()
        return None

    def is_installed(self) -> bool:
        if shutil.which("lmarena-bridge") or shutil.which("lmarena_bridge"):
            return True
        if importlib.util.find_spec("lmarena_bridge") is not None:
            return True
        return self._clone_root() is not None

    def is_running(self) -> bool:
        if self._process is not None and self._process.poll() is None:
            return True
        try:
            with socket.create_connection((self.host, self.port), timeout=0.2):
                return True
        except OSError:
            return False

    def _command(self) -> tuple[list[str], Path | None] | None:
        # Upstream CLI flags are not stable/verified. Only launch a local source
        # clone through its inspected ASGI entry point rather than guessing flags.
        root = self._clone_root()
        if root is None:
            return None
        python = root / ".venv" / "bin" / "python"
        executable_python = str(python) if python.is_file() else sys.executable
        if (root / "src" / "main.py").is_file():
            command = [
                executable_python,
                "-m",
                "uvicorn",
                "src.main:app",
                "--host",
                self.host,
                "--port",
                str(self.port),
            ]
        else:
            return None
        return command, root

    async def _healthy(self) -> bool:
        base_url = f"http://{self.host}:{self.port}"
        async with httpx.AsyncClient(timeout=1.5) as client:
            for path in ("/api/v1/health", "/health"):
                try:
                    response = await client.get(base_url + path)
                    if response.is_success:
                        return True
                except httpx.HTTPError:
                    continue
        return False

    async def start(self) -> bool:
        """Start the bridge if present and wait for its local health endpoint."""
        if self.is_running() and await self._healthy():
            return True
        resolved = self._command()
        if resolved is None:
            if self.is_installed():
                raise BridgeStartError(
                    "LMArenaBridge is present, but its CLI entry point is not verified. "
                    "Configure a local source clone path to start it safely."
                )
            return False
        command, working_directory = resolved
        self.log_path.parent.mkdir(parents=True, exist_ok=True)
        environment = os.environ.copy()
        environment["HOST"] = self.host
        environment["PORT"] = str(self.port)
        environment["PYTHONUNBUFFERED"] = "1"
        if working_directory:
            environment["PYTHONPATH"] = os.pathsep.join(
                filter(None, (str(working_directory), environment.get("PYTHONPATH", "")))
            )
        with self.log_path.open("ab") as log_file:
            try:
                self._process = subprocess.Popen(
                    command,
                    cwd=working_directory,
                    env=environment,
                    stdout=log_file,
                    stderr=subprocess.STDOUT,
                    start_new_session=True,
                )
            except OSError as exc:
                raise BridgeStartError(f"Could not start LMArenaBridge: {exc.__class__.__name__}") from exc

        deadline = time.monotonic() + self.startup_timeout
        while time.monotonic() < deadline:
            if self._process.poll() is not None:
                raise BridgeStartError("LMArenaBridge exited during startup; see bridge.log")
            if await self._healthy():
                return True
            await asyncio.sleep(0.5)
        await self.stop()
        raise BridgeStartError("LMArenaBridge did not become healthy before the startup timeout")

    async def stop(self) -> None:
        """Stop only the bridge process launched by this manager."""
        process = self._process
        if process is None or process.poll() is not None:
            self._process = None
            return
        process.terminate()
        try:
            await asyncio.to_thread(process.wait, 5)
        except subprocess.TimeoutExpired:
            process.kill()
            await asyncio.to_thread(process.wait, 5)
        self._process = None

    async def health_check(self) -> bool:
        """Return whether a bridge health endpoint responds successfully."""
        if not self.is_running():
            return False
        try:
            return await self._healthy()
        except httpx.HTTPError:
            return False


bridge_manager = BridgeManager()
