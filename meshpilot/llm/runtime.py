"""In-memory cache for non-secret provider settings stored in SQLite."""

from __future__ import annotations

from threading import RLock

DEFAULT_ARENA_BASE_URL = "http://127.0.0.1:8419/api/v1"

_DEFAULTS: dict[str, str] = {
    "arena_base_url": DEFAULT_ARENA_BASE_URL,
    "arena_bridge_path": "",
    "ollama_base_url": "",
    "custom_base_url": "",
    "custom_model": "",
    "searxng_url": "",
}
_values = dict(_DEFAULTS)
_lock = RLock()


def get_provider_setting(key: str) -> str:
    """Return a cached non-secret provider setting or its safe default."""
    with _lock:
        return _values.get(key, _DEFAULTS.get(key, ""))


def provider_settings_snapshot() -> dict[str, str]:
    """Return a copy of all cached non-secret provider settings."""
    with _lock:
        return dict(_values)


def configure_provider_settings(values: dict[str, str]) -> None:
    """Replace cached provider settings without persisting credentials here."""
    with _lock:
        for key, default in _DEFAULTS.items():
            value = values.get(key, default).strip()
            _values[key] = value.rstrip("/") if key.endswith("_base_url") and value else value


async def persist_provider_setting(key: str, value: str) -> None:
    """Persist a safe, non-secret setting to SQLite and update the runtime cache."""
    if key not in _DEFAULTS:
        raise KeyError(f"Unsupported non-secret provider setting: {key}")
    from meshpilot.db.database import database

    async with database.connect() as connection:
        await connection.execute(
            "INSERT INTO settings (key, value) VALUES (?, ?) "
            "ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            (key, value),
        )
    current = provider_settings_snapshot()
    current[key] = value
    configure_provider_settings(current)
