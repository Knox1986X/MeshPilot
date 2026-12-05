"""Pydantic response/request models used by the Phase 1 API surface."""

from typing import Any

from pydantic import BaseModel, ConfigDict


class StatusResponse(BaseModel):
    status: str = "not_implemented"


class FlexibleRequest(BaseModel):
    """Placeholder body model that accepts future endpoint payload fields."""

    model_config = ConfigDict(extra="allow")

    values: dict[str, Any] = {}
