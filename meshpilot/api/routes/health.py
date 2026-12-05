"""Liveness and statistics route stubs."""

from fastapi import APIRouter

from meshpilot.api.models import StatusResponse

router = APIRouter(tags=["health"])


@router.get("/health", response_model=StatusResponse)
async def health() -> StatusResponse:
    return StatusResponse()


@router.get("/stats", response_model=StatusResponse)
async def stats() -> StatusResponse:
    return StatusResponse()
