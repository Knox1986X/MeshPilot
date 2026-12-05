"""Memory API route stubs."""

from fastapi import APIRouter

from meshpilot.api.models import FlexibleRequest, StatusResponse

router = APIRouter(tags=["memory"])


@router.get("/memory", response_model=StatusResponse)
async def list_memory() -> StatusResponse:
    return StatusResponse()


@router.post("/memory", response_model=StatusResponse)
async def create_memory(_payload: FlexibleRequest) -> StatusResponse:
    return StatusResponse()


@router.put("/memory/{fact_id}", response_model=StatusResponse)
async def update_memory(fact_id: str, _payload: FlexibleRequest) -> StatusResponse:
    return StatusResponse()


@router.delete("/memory/{fact_id}", response_model=StatusResponse)
async def delete_memory(fact_id: str) -> StatusResponse:
    return StatusResponse()
