"""Search API for optional SearXNG and its local result cache."""

from __future__ import annotations

from fastapi import APIRouter, HTTPException

from meshpilot.api.schemas import (
    SearchCacheEntry,
    SearchCacheResponse,
    SearchHealthResponse,
    SearchRequest,
    SearchResponse,
    SearchResult,
)
from meshpilot.search.service import SearchUnavailable, search_service

router = APIRouter(tags=["search"])


@router.post("/search", response_model=SearchResponse)
async def search(payload: SearchRequest) -> SearchResponse:
    try:
        results, cached = await search_service.search(payload.query, max_results=payload.max_results)
    except ValueError as exc:
        raise HTTPException(status_code=422, detail=str(exc)) from exc
    except SearchUnavailable as exc:
        raise HTTPException(status_code=503, detail=str(exc)) from exc
    return SearchResponse(
        query=" ".join(payload.query.split()),
        results=[SearchResult(**result) for result in results],
        cached=cached,
    )


@router.get("/search/health", response_model=SearchHealthResponse)
async def search_health() -> SearchHealthResponse:
    healthy, error = await search_service.health()
    return SearchHealthResponse(configured=bool(search_service.base_url), healthy=healthy, error=error)


@router.get("/search/cache", response_model=SearchCacheResponse)
async def search_cache() -> SearchCacheResponse:
    entries = await search_service.cache_entries()
    return SearchCacheResponse(entries=[SearchCacheEntry(**entry) for entry in entries])


@router.delete("/search/cache")
async def clear_search_cache() -> dict[str, int]:
    return {"deleted": await search_service.clear_cache()}
