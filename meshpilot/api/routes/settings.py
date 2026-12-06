"""Provider settings: non-secret values in SQLite, credentials in the OS keyring."""

from __future__ import annotations

from urllib.parse import urlsplit

from fastapi import APIRouter, HTTPException

from meshpilot.api.schemas import SecretState, SettingsResponse, SettingsUpdate
from meshpilot.arena.bridge import bridge_manager
from meshpilot.db.database import database
from meshpilot.llm.runtime import DEFAULT_ARENA_BASE_URL, configure_provider_settings
from meshpilot.local.model import local_model_provider
from meshpilot.security.secrets import delete_secret, get_secret, set_secret

router = APIRouter(tags=["settings"])
SECRET_FIELDS = (
    "google_api_key",
    "groq_api_key",
    "arena_api_key",
    "openrouter_api_key",
    "custom_api_key",
)
PROVIDER_SETTING_DEFAULTS = {
    "arena_base_url": DEFAULT_ARENA_BASE_URL,
    "arena_bridge_path": "",
    "ollama_base_url": "",
    "custom_base_url": "",
    "custom_model": "",
    "searxng_url": "",
}


def _validate_base_url(value: str) -> str:
    normalized = value.strip().rstrip("/")
    if not normalized:
        return ""
    parsed = urlsplit(normalized)
    if (
        parsed.scheme not in {"http", "https"}
        or not parsed.hostname
        or parsed.username
        or parsed.password
        or parsed.query
        or parsed.fragment
    ):
        raise ValueError("Use an HTTP(S) base URL without embedded credentials, query parameters, or fragments")
    return normalized


async def load_runtime_provider_settings() -> None:
    """Load safe endpoint configuration from SQLite into provider objects' cache."""
    async with database.connect() as connection:
        cursor = await connection.execute(
            "SELECT key, value FROM settings WHERE key IN (?, ?, ?, ?, ?, ?)",
            tuple(PROVIDER_SETTING_DEFAULTS),
        )
        rows = {row["key"]: row["value"] for row in await cursor.fetchall()}
    configure_provider_settings({**PROVIDER_SETTING_DEFAULTS, **rows})


def _secret_states() -> tuple[dict[str, SecretState], bool]:
    try:
        return ({field: SecretState(is_set=bool(get_secret(field))) for field in SECRET_FIELDS}, True)
    except Exception:
        # Keep non-secret settings accessible when the OS keyring service is
        # temporarily unavailable, without falling back to insecure storage.
        return ({field: SecretState(is_set=False) for field in SECRET_FIELDS}, False)


async def _response() -> SettingsResponse:
    await load_runtime_provider_settings()
    values = dict(PROVIDER_SETTING_DEFAULTS)
    async with database.connect() as connection:
        cursor = await connection.execute(
            "SELECT key, value FROM settings WHERE key IN (?, ?, ?, ?, ?, ?)",
            tuple(PROVIDER_SETTING_DEFAULTS),
        )
        values.update({row["key"]: row["value"] for row in await cursor.fetchall()})
    secret_states, keyring_available = _secret_states()
    return SettingsResponse(
        google_api_key=secret_states["google_api_key"],
        groq_api_key=secret_states["groq_api_key"],
        arena_api_key=secret_states["arena_api_key"],
        openrouter_api_key=secret_states["openrouter_api_key"],
        custom_api_key=secret_states["custom_api_key"],
        arena_base_url=values["arena_base_url"],
        arena_bridge_path=values["arena_bridge_path"],
        ollama_base_url=values["ollama_base_url"],
        custom_base_url=values["custom_base_url"],
        custom_model=values["custom_model"],
        searxng_url=values["searxng_url"],
        arena_bridge_installed=bridge_manager.is_installed(),
        arena_bridge_running=await bridge_manager.health_check(),
        local_model_present=local_model_provider.model_path.is_file(),
        keyring_available=keyring_available,
    )


@router.get("/settings", response_model=SettingsResponse)
async def get_settings() -> SettingsResponse:
    try:
        return await _response()
    except Exception as exc:
        raise HTTPException(status_code=503, detail="Could not access provider settings or OS keyring") from exc


@router.put("/settings", response_model=SettingsResponse)
async def update_settings(payload: SettingsUpdate) -> SettingsResponse:
    try:
        values = payload.model_dump()
        for field in SECRET_FIELDS:
            if field not in payload.model_fields_set:
                continue
            value = (values[field] or "").strip()
            if value:
                set_secret(field, value)
            else:
                delete_secret(field)

        non_secret_updates: dict[str, str] = {}
        for field in PROVIDER_SETTING_DEFAULTS:
            if field not in payload.model_fields_set:
                continue
            value = values[field] or ""
            if field.endswith("_base_url") or field == "searxng_url":
                try:
                    value = _validate_base_url(value)
                except ValueError as exc:
                    raise HTTPException(status_code=422, detail=str(exc)) from exc
            else:
                value = value.strip()
            non_secret_updates[field] = value

        if non_secret_updates:
            async with database.connect() as connection:
                for key, value in non_secret_updates.items():
                    await connection.execute(
                        "INSERT INTO settings (key, value) VALUES (?, ?) "
                        "ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                        (key, value),
                    )
            await load_runtime_provider_settings()
        return await _response()
    except HTTPException:
        raise
    except Exception as exc:
        raise HTTPException(status_code=503, detail="Could not update provider settings or OS keyring") from exc
