"""MeshPilot start, setup, and doctor commands."""

from __future__ import annotations

import argparse
import asyncio
import getpass
import shutil
import socket
import subprocess
import sys
import threading
import uuid
import webbrowser
from collections.abc import Sequence
from pathlib import Path
from typing import TextIO

import uvicorn

from meshpilot.arena.bridge import BridgeStartError, bridge_manager
from meshpilot.db.database import database
from meshpilot.llm.providers.google import GoogleProvider
from meshpilot.llm.providers.groq import GroqProvider
from meshpilot.llm.runtime import persist_provider_setting
from meshpilot.local.model import local_model_provider
from meshpilot.security.secrets import delete_secret, get_secret, set_secret


class CheckResult:
    """One human-readable health check result."""

    def __init__(self, name: str, passed: bool, detail: str) -> None:
        self.name = name
        self.passed = passed
        self.detail = detail


def _print_check(result: CheckResult, stream: TextIO | None = None) -> None:
    output_stream = stream or sys.stdout
    if output_stream.isatty():
        color = "\033[32m" if result.passed else "\033[31m"
        reset = "\033[0m"
    else:
        color = reset = ""
    label = "PASS" if result.passed else "FAIL"
    print(f"{color}[{label}]{reset} {result.name}: {result.detail}", file=output_stream)


def _save_optional_secret(provider_name: str, secret_name: str) -> bool:
    try:
        value = getpass.getpass(f"{provider_name} API key (Enter to skip): ").strip()
        if not value:
            print(f"Skipped {provider_name} key.")
            return True
        set_secret(secret_name, value)
        if get_secret(secret_name) != value:
            print(f"Could not verify the {provider_name} key in the OS keyring.")
            return False
        print(f"{provider_name} key saved to the OS keyring.")
        return True
    except Exception as exc:
        print(f"Could not access the OS keyring: {exc.__class__.__name__}")
        return False


async def _initialize_and_persist_setting(key: str, value: str) -> None:
    await database.initialize()
    await persist_provider_setting(key, value)


def _save_setting(key: str, value: str) -> bool:
    try:
        asyncio.run(_initialize_and_persist_setting(key, value))
        return True
    except Exception as exc:
        print(f"Could not save {key} in SQLite: {exc.__class__.__name__}")
        return False


async def _download_model_with_progress() -> bool:
    succeeded = False
    async for event in local_model_provider.download_model():
        if event["type"] == "progress":
            percent = event.get("percent")
            downloaded = int(event.get("downloaded_bytes", 0))
            if percent is None:
                print(f"Downloaded {downloaded / (1024 ** 2):.1f} MiB", end="\r", flush=True)
            else:
                print(f"Downloading Qwen3: {percent:.1f}%", end="\r", flush=True)
        elif event["type"] == "done":
            print(f"\nLocal model ready at {event['path']}")
            succeeded = True
        elif event["type"] == "error":
            print(f"\nModel download failed: {event['message']}")
    return succeeded


async def _check_bridge_for_setup() -> None:
    try:
        if await bridge_manager.start():
            print("LMArenaBridge is healthy on http://127.0.0.1:8419.")
        else:
            print("LMArenaBridge was not found. Install a trusted local clone to enable Arena.")
    except BridgeStartError as exc:
        print(f"LMArenaBridge did not start: {exc}")
    finally:
        # If setup started a child process, leave lifecycle ownership to the
        # MeshPilot server rather than creating an orphaned bridge process.
        await bridge_manager.stop()


def run_setup() -> bool:
    """Configure credentials, optional provider URLs, Arena bridge, and local model."""
    print("MeshPilot setup — API keys are saved only in your OS keyring.")
    secrets = (
        ("Google AI Studio", "google_api_key"),
        ("Groq", "groq_api_key"),
        ("Arena bridge client", "arena_api_key"),
        ("OpenRouter", "openrouter_api_key"),
        ("Custom endpoint", "custom_api_key"),
    )
    for provider_name, secret_name in secrets:
        if not _save_optional_secret(provider_name, secret_name):
            return False

    bridge_path = input("LMArenaBridge clone directory (Enter to auto-detect/skip): ").strip()
    if bridge_path:
        candidate = Path(bridge_path).expanduser()
        if not candidate.is_dir():
            print("That directory does not exist; Arena bridge was not configured.")
        elif not _save_setting("arena_bridge_path", str(candidate.resolve())):
            return False

    asyncio.run(_check_bridge_for_setup())

    ollama_url = input("Optional Ollama OpenAI-compatible base URL (Enter to skip): ").strip()
    if ollama_url and not _save_setting("ollama_base_url", ollama_url):
        return False
    custom_url = input("Custom OpenAI-compatible base URL (Enter to skip): ").strip()
    if custom_url and not _save_setting("custom_base_url", custom_url):
        return False
    if custom_url:
        custom_model = input("Custom endpoint model ID (optional): ").strip()
        if custom_model and not _save_setting("custom_model", custom_model):
            return False

    if input("Download Qwen3-4B Q4_K_M locally (~2.5 GB)? [y/N]: ").strip().lower() in {"y", "yes"}:
        if not asyncio.run(_download_model_with_progress()):
            return False
    return True


def _keyring_check() -> CheckResult:
    test_name = f"doctor-{uuid.uuid4()}"
    test_value = str(uuid.uuid4())
    try:
        set_secret(test_name, test_value)
        success = get_secret(test_name) == test_value
        return CheckResult("OS keyring", success, "read/write verified" if success else "read-back did not match")
    except Exception as exc:
        return CheckResult("OS keyring", False, f"unavailable ({exc.__class__.__name__})")
    finally:
        try:
            delete_secret(test_name)
        except Exception:
            pass


def _docker_check() -> CheckResult:
    if shutil.which("docker") is None:
        return CheckResult("Docker", True, "optional; docker executable not found")
    try:
        result = subprocess.run(
            ["docker", "info"],
            check=False,
            capture_output=True,
            text=True,
            timeout=5,
        )
        if result.returncode == 0:
            return CheckResult("Docker", True, "daemon is running")
        return CheckResult("Docker", True, "optional; daemon is not responding")
    except (OSError, subprocess.TimeoutExpired):
        return CheckResult("Docker", True, "optional; could not query the Docker daemon")


def _port_check(host: str = "127.0.0.1", port: int = 8420) -> CheckResult:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as listener:
        try:
            listener.bind((host, port))
        except OSError:
            return CheckResult("Port 8420", False, "already in use")
    return CheckResult("Port 8420", True, "available")


def run_doctor() -> bool:
    """Check keyring, configured provider credentials, Docker, and port 8420."""
    keyring_result = _keyring_check()
    checks = [keyring_result]
    providers = (
        ("Google AI Studio", GoogleProvider()),
        ("Groq", GroqProvider()),
    )

    async def check_provider_apis() -> list[bool | BaseException]:
        return await asyncio.gather(*(provider.health_check() for _, provider in providers), return_exceptions=True)

    provider_results = asyncio.run(check_provider_apis())
    for (name, provider), result in zip(providers, provider_results, strict=True):
        is_configured = getattr(provider, "is_configured", None)
        try:
            configured = bool(is_configured()) if callable(is_configured) else True
        except Exception:
            configured = False
        if not configured:
            checks.append(CheckResult(name, True, "optional; no API key configured"))
            continue
        healthy = result is True
        if isinstance(result, BaseException):
            detail = f"API check failed ({result.__class__.__name__})"
        else:
            detail = "API check succeeded" if healthy else "API check failed"
        checks.append(CheckResult(name, healthy, detail))
    checks.extend((_docker_check(), _port_check()))
    for result in checks:
        _print_check(result)
    return all(result.passed for result in checks)


def _open_browser(url: str) -> None:
    webbrowser.open(url)


def main(argv: Sequence[str] | None = None) -> None:
    """Dispatch CLI subcommands or start the local web server."""
    parser = argparse.ArgumentParser(prog="meshpilot", description="Start and configure MeshPilot")
    parser.add_argument("--host", default="127.0.0.1", help="interface to bind (default: 127.0.0.1)")
    parser.add_argument("--port", type=int, default=8420, help="HTTP port (default: 8420)")
    parser.add_argument("--desktop", action="store_true", help="run in a native window with a system tray")
    subparsers = parser.add_subparsers(dest="command")
    subparsers.add_parser("setup", help="store provider API keys in the OS keyring")
    subparsers.add_parser("doctor", help="check keyring, provider APIs, Docker, and port availability")
    args = parser.parse_args(argv)

    if args.command == "setup":
        if not run_setup():
            raise SystemExit(1)
        return
    if args.command == "doctor":
        if not run_doctor():
            raise SystemExit(1)
        return
    if args.desktop:
        from meshpilot.desktop import DesktopApplication, DesktopLaunchError

        try:
            DesktopApplication(port=args.port).run()
        except DesktopLaunchError as exc:
            raise SystemExit(str(exc)) from exc
        return

    url = f"http://localhost:{args.port}"
    threading.Timer(1.0, _open_browser, args=(url,)).start()
    uvicorn.run("meshpilot.api.app:app", host=args.host, port=args.port, reload=False)


if __name__ == "__main__":
    main()
