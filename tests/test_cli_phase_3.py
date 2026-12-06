"""CLI setup and doctor command tests."""

from __future__ import annotations

import pytest

from meshpilot.cli import main as cli


def test_setup_saves_credentials_only_to_keyring(monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    stored: dict[str, str] = {}
    values = iter(("google-secret", "", "", "", ""))
    answers = iter(("", "", "", "n"))
    monkeypatch.setattr(cli.getpass, "getpass", lambda _prompt: next(values))
    monkeypatch.setattr("builtins.input", lambda _prompt: next(answers))
    monkeypatch.setattr(cli, "set_secret", lambda key, value: stored.__setitem__(key, value))
    monkeypatch.setattr(cli, "get_secret", lambda key: stored.get(key))

    assert cli.run_setup() is True
    assert stored == {"google_api_key": "google-secret"}
    output = capsys.readouterr().out
    assert "saved to the OS keyring" in output
    assert "google-secret" not in output


def test_doctor_reports_pass_when_checks_succeed(monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    class HealthyProvider:
        async def health_check(self) -> bool:
            return True

    monkeypatch.setattr(cli, "GoogleProvider", HealthyProvider)
    monkeypatch.setattr(cli, "GroqProvider", HealthyProvider)
    monkeypatch.setattr(cli, "_keyring_check", lambda: cli.CheckResult("OS keyring", True, "verified"))
    monkeypatch.setattr(cli, "_docker_check", lambda: cli.CheckResult("Docker", True, "running"))
    monkeypatch.setattr(cli, "_port_check", lambda: cli.CheckResult("Port 8420", True, "available"))

    assert cli.run_doctor() is True
    assert capsys.readouterr().out.count("[PASS]") == 5


def test_doctor_returns_failure_if_a_check_fails(monkeypatch: pytest.MonkeyPatch) -> None:
    class UnavailableProvider:
        async def health_check(self) -> bool:
            return False

    monkeypatch.setattr(cli, "GoogleProvider", UnavailableProvider)
    monkeypatch.setattr(cli, "GroqProvider", UnavailableProvider)
    monkeypatch.setattr(cli, "_keyring_check", lambda: cli.CheckResult("OS keyring", True, "verified"))
    monkeypatch.setattr(cli, "_docker_check", lambda: cli.CheckResult("Docker", True, "running"))
    monkeypatch.setattr(cli, "_port_check", lambda: cli.CheckResult("Port 8420", True, "available"))

    assert cli.run_doctor() is False
