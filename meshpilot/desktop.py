"""Native desktop shell: local API, WebKit window, and system-tray lifecycle."""

from __future__ import annotations

import logging
import os
import shutil
import socket
import sys
import threading
import time
from pathlib import Path
from typing import Any

import uvicorn

from meshpilot.api.app import app

LOGGER = logging.getLogger("meshpilot.desktop")
DEFAULT_HOST = "127.0.0.1"
DEFAULT_PORT = 8420


class DesktopLaunchError(RuntimeError):
    """Raised when the desktop window or its local API cannot start."""


class DesktopApplication:
    """Own the FastAPI server and hide the desktop window to the tray on close."""

    def __init__(self, *, host: str = DEFAULT_HOST, port: int = DEFAULT_PORT) -> None:
        self.host = host
        self.port = port
        self.url = f"http://{host}:{port}"
        self.server: uvicorn.Server | None = None
        self.server_thread: threading.Thread | None = None
        self.window: Any | None = None
        self.tray_icon: Any | None = None
        self.quitting = False

    @staticmethod
    def _configure_gui_environment() -> None:
        """Prefer XWayland for GTK/WebKit when the current Wayland renderer fails."""
        requested_backend = os.environ.get("MESHPILOT_GDK_BACKEND")
        if requested_backend:
            os.environ["GDK_BACKEND"] = requested_backend
        elif (
            sys.platform.startswith("linux")
            and os.environ.get("WAYLAND_DISPLAY")
            and os.environ.get("DISPLAY")
        ):
            # GTK and the tray run in the same process. Using XWayland avoids
            # known GDK protocol failures in some WebKitGTK desktop sessions.
            os.environ["GDK_BACKEND"] = "x11"
        if sys.platform.startswith("linux") and os.environ.get("WAYLAND_DISPLAY"):
            # Some Mesa/GBM combinations cannot allocate the DMA-BUF surface
            # WebKitGTK requests under Wayland (blank window / invalid argument).
            # The UI is lightweight, so use its compatible non-DMA-BUF renderer.
            os.environ.setdefault("WEBKIT_DISABLE_DMABUF_RENDERER", "1")

    def _ensure_port_available(self) -> None:
        with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as probe:
            probe.settimeout(0.2)
            if probe.connect_ex((self.host, self.port)) == 0:
                raise DesktopLaunchError(
                    f"Port {self.port} is already in use. Close the other MeshPilot instance first."
                )

    def _start_backend(self, timeout: float = 30.0) -> None:
        self._ensure_port_available()
        config = uvicorn.Config(
            app,
            host=self.host,
            port=self.port,
            log_level="warning",
            access_log=False,
        )
        self.server = uvicorn.Server(config)
        self.server_thread = threading.Thread(
            target=self.server.run,
            name="meshpilot-api",
            daemon=True,
        )
        self.server_thread.start()
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline:
            if self.server.started:
                return
            if not self.server_thread.is_alive():
                self._stop_backend()
                raise DesktopLaunchError("The local API exited before it was ready; see the terminal output.")
            time.sleep(0.1)
        self._stop_backend()
        raise DesktopLaunchError(f"The local API did not start within {timeout:g} seconds.")

    @staticmethod
    def _create_tray_image() -> Any:
        from PIL import Image, ImageDraw

        image = Image.new("RGBA", (64, 64), (0, 0, 0, 0))
        draw = ImageDraw.Draw(image)
        draw.rounded_rectangle((3, 3, 61, 61), radius=17, fill=(34, 211, 238, 255))
        draw.text((18, 15), "M", fill=(8, 20, 39, 255), stroke_width=1)
        return image

    def _start_tray(self) -> None:
        try:
            import pystray
        except Exception as exc:
            raise DesktopLaunchError(
                "Could not initialize pystray. Install the [desktop] extra and Nobara tray packages."
            ) from exc

        menu = pystray.Menu(
            pystray.MenuItem("Show MeshPilot", self._show_window, default=True),
            pystray.MenuItem("Hide to tray", self._hide_window),
            pystray.Menu.SEPARATOR,
            pystray.MenuItem("Open in browser", self._open_browser),
            pystray.MenuItem("Quit", self._quit),
        )
        self.tray_icon = pystray.Icon(
            "meshpilot",
            self._create_tray_image(),
            "MeshPilot",
            menu,
        )
        try:
            self.tray_icon.run_detached()
        except Exception as exc:
            self.tray_icon = None
            raise DesktopLaunchError(
                "Could not initialize the system tray. Check the desktop AppIndicator/GTK packages."
            ) from exc

    def _show_window(self, *_args: Any) -> None:
        if self.window is not None:
            self.window.show()
            self.window.restore()

    def _hide_window(self, *_args: Any) -> None:
        if self.window is not None:
            self.window.hide()

    def _open_browser(self, *_args: Any) -> None:
        import webbrowser

        webbrowser.open(self.url)

    def _quit(self, *_args: Any) -> None:
        self.quitting = True
        if self.window is not None:
            self.window.destroy()
        else:
            self._stop_backend()
        if self.tray_icon is not None:
            self.tray_icon.stop()

    def _on_window_closing(self) -> bool:
        if self.quitting:
            return True
        if self.window is not None:
            self.window.hide()
        return False

    @staticmethod
    def _clear_webview_cache(storage_path: Path) -> None:
        """Discard WebKit's persistent HTTP/DOM cache while retaining local state."""
        for cache_name in ("cache", "domcache"):
            cache_dir = storage_path / cache_name
            if cache_dir.exists():
                shutil.rmtree(cache_dir)

    def _stop_backend(self) -> None:
        if self.server is not None:
            self.server.should_exit = True
        if self.server_thread is not None:
            self.server_thread.join(timeout=10)
            if self.server_thread.is_alive() and self.server is not None:
                self.server.force_exit = True
                self.server_thread.join(timeout=2)
        self.server = None
        self.server_thread = None

    def run(self) -> None:
        """Start a private loopback API and the native webview/tray UI."""
        self._configure_gui_environment()
        try:
            import webview
        except ImportError as exc:
            raise DesktopLaunchError(
                "Desktop extras are missing. Reinstall MeshPilot with the [desktop] extra."
            ) from exc

        self._start_backend()
        try:
            self._start_tray()
            self.window = webview.create_window(
                "MeshPilot",
                self.url,
                width=1280,
                height=820,
                min_size=(760, 560),
                text_select=True,
            )
            self.window.events.closing += self._on_window_closing
            data_home = Path(os.environ.get("XDG_DATA_HOME", Path.home() / ".local" / "share"))
            storage_path = data_home / "meshpilot" / "webview"
            storage_path.mkdir(parents=True, exist_ok=True)
            self._clear_webview_cache(storage_path)
            webview.start(
                debug=False,
                gui="gtk",
                private_mode=False,
                storage_path=str(storage_path),
            )
        finally:
            self.quitting = True
            if self.tray_icon is not None:
                try:
                    self.tray_icon.stop()
                except Exception:
                    LOGGER.exception("Could not stop the system tray icon cleanly")
            self._stop_backend()


def main() -> None:
    """Entry point for the native desktop application."""
    try:
        DesktopApplication().run()
    except DesktopLaunchError as exc:
        raise SystemExit(str(exc)) from exc
