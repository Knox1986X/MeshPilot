"""Model discovery and provider-health endpoints."""

from fastapi import APIRouter

from meshpilot.api.schemas import ModelsResponse, ProviderHealthResponse
from meshpilot.llm.router import llm_router

router = APIRouter(tags=["models"])


@router.get("/models", response_model=ModelsResponse)
async def list_models() -> ModelsResponse:
    return ModelsResponse(providers=llm_router.available_models())


@router.get("/providers/health", response_model=ProviderHealthResponse)
async def provider_health() -> ProviderHealthResponse:
    return ProviderHealthResponse(providers=await llm_router.health())
