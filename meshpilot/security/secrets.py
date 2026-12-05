"""OS keyring helpers for provider credentials. Secrets never enter SQLite."""

from __future__ import annotations

import keyring

SERVICE_NAME = "meshpilot"


def get_secret(key: str) -> str | None:
    """Read one secret from the user's configured OS keyring."""
    return keyring.get_password(SERVICE_NAME, key)


def set_secret(key: str, value: str) -> None:
    """Store one secret in the user's configured OS keyring."""
    keyring.set_password(SERVICE_NAME, key, value)


def delete_secret(key: str) -> None:
    """Delete one secret from the user's keyring, if present."""
    try:
        keyring.delete_password(SERVICE_NAME, key)
    except keyring.errors.PasswordDeleteError:
        return
