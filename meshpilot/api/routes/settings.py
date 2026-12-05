"""Provider-key settings, backed exclusively by the OS keyring."""

from fastapi import APIRouter, HTTPException

from meshpilot.api.schemas import SecretState, SettingsResponse, SettingsUpdate
from meshpilot.security.secrets import delete_secret, get_secret, set_secret

router = APIRouter(tags=["settings"])
SECRET_FIELDS = ("google_api_key", "groq_api_key")


def _settings_response() -> SettingsResponse:
    return SettingsResponse(
        google_api_key=SecretState(is_set=bool(get_secret("google_api_key"))),
        groq_api_key=SecretState(is_set=bool(get_secret("groq_api_key"))),
    )


@router.get("/settings", response_model=SettingsResponse)
async def get_settings() -> SettingsResponse:
    try:
        return _settings_response()
    except Exception as exc:
        raise HTTPException(status_code=503, detail="The OS keyring is unavailable") from exc


@router.put("/settings", response_model=SettingsResponse)
async def update_settings(payload: SettingsUpdate) -> SettingsResponse:
    try:
        values = payload.model_dump()
        for field in SECRET_FIELDS:
            if field not in payload.model_fields_set:
                continue
            value = values[field]
            if value:
                set_secret(field, value)
            else:
                delete_secret(field)
        return _settings_response()
    except Exception as exc:
        raise HTTPException(status_code=503, detail="Could not update credentials in the OS keyring") from exc
