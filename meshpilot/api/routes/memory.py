"""CRUD endpoints for explicitly managed local cross-chat memory."""

from fastapi import APIRouter, HTTPException

from meshpilot.api.schemas import (
    MemoryFact as MemoryFactSchema,
)
from meshpilot.api.schemas import (
    MemoryFactDeleteResponse,
    MemoryFactListResponse,
    MemoryFactRequest,
)
from meshpilot.memory.service import (
    MemoryFactNotFound,
    MemoryValidationError,
    memory_service,
)

router = APIRouter(tags=["memory"])


@router.get("/memory", response_model=MemoryFactListResponse)
async def list_memory() -> MemoryFactListResponse:
    return MemoryFactListResponse(facts=await memory_service.list_facts())


@router.post("/memory", response_model=MemoryFactSchema, status_code=201)
async def create_memory(payload: MemoryFactRequest) -> MemoryFactSchema:
    try:
        return MemoryFactSchema(**(await memory_service.create_fact(payload.key, payload.value)))
    except MemoryValidationError as exc:
        raise HTTPException(status_code=422, detail=str(exc)) from exc


@router.put("/memory/{fact_id}", response_model=MemoryFactSchema)
async def update_memory(fact_id: str, payload: MemoryFactRequest) -> MemoryFactSchema:
    try:
        return MemoryFactSchema(**(await memory_service.update_fact(fact_id, payload.key, payload.value)))
    except MemoryFactNotFound as exc:
        raise HTTPException(status_code=404, detail="Memory fact was not found") from exc
    except MemoryValidationError as exc:
        raise HTTPException(status_code=422, detail=str(exc)) from exc


@router.delete("/memory/{fact_id}", response_model=MemoryFactDeleteResponse)
async def delete_memory(fact_id: str) -> MemoryFactDeleteResponse:
    if not await memory_service.delete_fact(fact_id):
        raise HTTPException(status_code=404, detail="Memory fact was not found")
    return MemoryFactDeleteResponse(deleted=True, id=fact_id)
