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
from typing import TextIO

import uvicorn

from meshpilot.llm.providers.google import GoogleProvider
from meshpilot.llm.providers.groq import GroqProvider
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


def run_setup() -> bool:
    """Prompt for optional provider keys and verify each keyring write."""
    print("MeshPilot setup — provider credentials are stored in your OS keyring.")
    prompts = (
        ("Google AI Studio", "google_api_key"),
        ("Groq", "groq_api_key"),
    )
    for provider_name, secret_name in prompts:
        try:
            value = getpass.getpass(f"{provider_name} API key (Enter to skip): ").strip()
            if not value:
                print(f"Skipped {provider_name}.")
                continue
            set_secret(secret_name, value)
            if get_secret(secret_name) != value:
                print(f"Could not verify the {provider_name} key in the OS keyring.")
                return False
            print(f"{provider_name} key saved to the OS keyring.")
        except Exception as exc:
            print(f"Could not access the OS keyring: {exc.__class__.__name__}")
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
        return CheckResult("Docker", False, "docker executable not found")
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
        return CheckResult("Docker", False, "daemon is not responding")
    except (OSError, subprocess.TimeoutExpired):
        return CheckResult("Docker", False, "could not query the Docker daemon")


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
    for (name, _provider), result in zip(providers, provider_results, strict=True):
        healthy = result is True
        if isinstance(result, BaseException):
            detail = f"API check failed ({result.__class__.__name__})"
        else:
            detail = "API check succeeded" if healthy else "missing key or API check failed"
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

    url = f"http://localhost:{args.port}"
    threading.Timer(1.0, _open_browser, args=(url,)).start()
    uvicorn.run("meshpilot.api.app:app", host=args.host, port=args.port, reload=False)


if __name__ == "__main__":
    main()
