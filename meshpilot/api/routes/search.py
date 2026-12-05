"""Search API route stubs."""

from fastapi import APIRouter

from meshpilot.api.models import FlexibleRequest, StatusResponse

router = APIRouter(tags=["search"])


@router.post("/search", response_model=StatusResponse)
async def search(_payload: FlexibleRequest) -> StatusResponse:
    return StatusResponse()


@router.get("/search/cache", response_model=StatusResponse)
async def search_cache() -> StatusResponse:
    return StatusResponse()
