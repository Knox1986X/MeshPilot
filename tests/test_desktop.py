"""Tests for desktop lifecycle controls without requiring a graphical session."""

from __future__ import annotations

import os
import socket
import sys
from pathlib import Path
import types
from typing import Any

from meshpilot.desktop import DesktopApplication


class StubWindow:
    def __init__(self) -> None:
        self.calls: list[str] = []

    def hide(self) -> None:
        self.calls.append("hide")

    def show(self) -> None:
        self.calls.append("show")

    def restore(self) -> None:
        self.calls.append("restore")


def test_desktop_starts_and_stops_loopback_api() -> None:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as listener:
        listener.bind(("127.0.0.1", 0))
        port = listener.getsockname()[1]

    desktop = DesktopApplication(port=port)
    desktop._start_backend(timeout=10)
    try:
        assert desktop.server is not None and desktop.server.started
        with socket.create_connection(("127.0.0.1", port), timeout=1):
            pass
    finally:
        desktop._stop_backend()

    assert desktop.server_thread is None


def test_startup_clears_webview_cache_but_preserves_local_state(tmp_path: Path) -> None:
    for directory in ("cache", "domcache", "localstorage"):
        target = tmp_path / directory
        target.mkdir()
        (target / "marker").write_text("keep-or-clear")

    DesktopApplication._clear_webview_cache(tmp_path)

    assert not (tmp_path / "cache").exists()
    assert not (tmp_path / "domcache").exists()
    assert (tmp_path / "localstorage" / "marker").read_text() == "keep-or-clear"


def test_window_close_hides_to_tray_unless_quitting() -> None:
    desktop = DesktopApplication()
    window = StubWindow()
    desktop.window = window

    assert desktop._on_window_closing() is False
    assert window.calls == ["hide"]

    desktop.quitting = True
    assert desktop._on_window_closing() is True
    assert window.calls == ["hide"]


def test_tray_show_restores_the_window() -> None:
    desktop = DesktopApplication()
    window = StubWindow()
    desktop.window = window

    desktop._show_window(None, None)

    assert window.calls == ["show", "restore"]


def test_wayland_uses_xwayland_for_gtk_when_available(monkeypatch: Any) -> None:
    monkeypatch.setenv("WAYLAND_DISPLAY", "wayland-0")
    monkeypatch.setenv("DISPLAY", ":0")
    monkeypatch.delenv("MESHPILOT_GDK_BACKEND", raising=False)
    monkeypatch.delenv("GDK_BACKEND", raising=False)
    monkeypatch.delenv("WEBKIT_DISABLE_DMABUF_RENDERER", raising=False)

    DesktopApplication._configure_gui_environment()

    assert os.environ["GDK_BACKEND"] == "x11"
    assert os.environ["WEBKIT_DISABLE_DMABUF_RENDERER"] == "1"


def test_explicit_gdk_backend_override_is_respected(monkeypatch: Any) -> None:
    monkeypatch.setenv("WAYLAND_DISPLAY", "wayland-0")
    monkeypatch.setenv("DISPLAY", ":0")
    monkeypatch.setenv("MESHPILOT_GDK_BACKEND", "wayland")
    monkeypatch.setenv("WEBKIT_DISABLE_DMABUF_RENDERER", "0")

    DesktopApplication._configure_gui_environment()

    assert os.environ["GDK_BACKEND"] == "wayland"
    assert os.environ["WEBKIT_DISABLE_DMABUF_RENDERER"] == "0"


def test_tray_menu_is_created_without_starting_a_graphical_session(monkeypatch: Any) -> None:
    module = types.ModuleType("pystray")
    module.MenuItem = lambda *args, **kwargs: (args, kwargs)  # type: ignore[attr-defined]

    class Menu:
        SEPARATOR = object()

        def __init__(self, *items: Any) -> None:
            self.items = items

    class Icon:
        def __init__(self, *args: Any) -> None:
            self.args = args
            self.started = False

        def run_detached(self) -> None:
            self.started = True

    module.Menu = Menu  # type: ignore[attr-defined]
    module.Icon = Icon  # type: ignore[attr-defined]
    monkeypatch.setitem(sys.modules, "pystray", module)

    desktop = DesktopApplication()
    desktop._start_tray()

    assert desktop.tray_icon.started is True
    assert desktop.tray_icon.args[2] == "MeshPilot"
    assert len(desktop.tray_icon.args[3].items) == 5


def test_desktop_cli_flag_dispatches_to_native_shell(monkeypatch: Any) -> None:
    from meshpilot import desktop as desktop_module
    from meshpilot.cli import main as cli_module

    calls: list[int] = []

    class StubDesktop:
        def __init__(self, *, port: int) -> None:
            calls.append(port)

        def run(self) -> None:
            calls.append(1)

    monkeypatch.setattr(desktop_module, "DesktopApplication", StubDesktop)
    cli_module.main(["--desktop", "--port", "8421"])

    assert calls == [8421, 1]
