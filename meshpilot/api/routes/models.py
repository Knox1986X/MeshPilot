"""Model discovery, health dashboard, provider retry, and local model setup."""

from __future__ import annotations

import asyncio
import json
import os
import shutil
from collections.abc import AsyncIterator

import httpx
from fastapi import APIRouter, File, HTTPException, UploadFile
from sse_starlette.sse import EventSourceResponse

from meshpilot.api.schemas import (
    LocalModelArtifact,
    LocalModelDownloadRequest,
    LocalModelSearchRequest,
    LocalModelSearchResponse,
    LocalModelSourceIssue,
    LocalModelStatus,
    ModelsResponse,
    ProviderHealthResponse,
    ProviderRetryResponse,
)
from meshpilot.llm.router import llm_router
from meshpilot.local.catalog import model_catalog
from meshpilot.local.model import local_model_provider

router = APIRouter(tags=["models"])
_model_download_lock = asyncio.Lock()
MAX_GGUF_UPLOAD_BYTES = 8 * 1024 * 1024 * 1024


@router.get("/models", response_model=ModelsResponse)
async def list_models() -> ModelsResponse:
    catalog = getattr(llm_router, "model_catalog", None)
    providers = (
        await catalog() if catalog is not None else llm_router.available_models()
    )
    return ModelsResponse(providers=providers)


@router.get("/providers/health", response_model=ProviderHealthResponse)
async def provider_health() -> ProviderHealthResponse:
    return ProviderHealthResponse(providers=await llm_router.health())


@router.post("/providers/{provider_name}/retry", response_model=ProviderRetryResponse)
async def retry_provider(provider_name: str) -> ProviderRetryResponse:
    try:
        return ProviderRetryResponse(**(await llm_router.retry_provider(provider_name)))
    except KeyError as exc:
        raise HTTPException(
            status_code=404, detail=f"Unknown provider '{provider_name}'"
        ) from exc


@router.get("/local/model/status", response_model=LocalModelStatus)
async def local_model_status() -> LocalModelStatus:
    path = local_model_provider.model_path
    return LocalModelStatus(
        installed=path.is_file(),
        path=str(path),
        size_bytes=path.stat().st_size if path.is_file() else None,
        **local_model_provider.runtime_status(),
    )


@router.post("/local/models/search", response_model=LocalModelSearchResponse)
async def search_local_models(
    request: LocalModelSearchRequest,
) -> LocalModelSearchResponse:
    results, issues = await model_catalog.search(request.query, request.limit)
    return LocalModelSearchResponse(
        results=[LocalModelArtifact(**artifact.as_dict()) for artifact in results],
        source_issues=[
            LocalModelSourceIssue(source=issue.source, error=issue.error)
            for issue in issues
        ],
    )


@router.post("/local/models/download")
async def download_catalog_model(
    request: LocalModelDownloadRequest,
) -> EventSourceResponse:
    if _model_download_lock.locked():
        raise HTTPException(
            status_code=409,
            detail="A local model download or upload is already in progress",
        )
    await _model_download_lock.acquire()
    try:
        artifact = await model_catalog.get_verified_artifact(
            request.source,
            request.repository_id,
            request.revision,
            request.filename,
        )
    except asyncio.CancelledError:
        _model_download_lock.release()
        raise
    except (httpx.HTTPError, ValueError) as exc:
        _model_download_lock.release()
        raise HTTPException(
            status_code=422, detail=f"Could not verify selected model artifact: {exc}"
        ) from exc
    except (
        Exception
    ) as exc:  # Always release the shared transfer lock on malformed hub data.
        _model_download_lock.release()
        raise HTTPException(
            status_code=502, detail="The selected model hub returned invalid metadata"
        ) from exc

    async def event_source() -> AsyncIterator[dict[str, str]]:
        try:
            async for event in model_catalog.download(
                artifact,
                local_model_provider.model_path,
                installer=local_model_provider.install_catalog_model,
            ):
                yield {"data": json.dumps(event, ensure_ascii=False)}
            yield {"data": "[DONE]"}
        finally:
            _model_download_lock.release()

    return EventSourceResponse(event_source(), ping=15)


@router.post("/local/model/download")
async def download_local_model() -> EventSourceResponse:
    if _model_download_lock.locked():
        raise HTTPException(
            status_code=409, detail="A local model download is already in progress"
        )
    await _model_download_lock.acquire()

    async def event_source() -> AsyncIterator[dict[str, str]]:
        try:
            async for event in local_model_provider.download_model():
                yield {"data": json.dumps(event, ensure_ascii=False)}
            yield {"data": "[DONE]"}
        finally:
            _model_download_lock.release()

    return EventSourceResponse(event_source(), ping=15)


@router.post("/local/model/upload")
async def upload_local_model(file: UploadFile = File(...)) -> EventSourceResponse:  # noqa: B008
    """Accept a user-selected GGUF and report installation progress over SSE."""
    if not file.filename or not file.filename.casefold().endswith(".gguf"):
        await file.close()
        raise HTTPException(status_code=422, detail="Choose a GGUF model file")
    file.file.seek(0, 2)
    total = file.file.tell()
    if total < 8 or total > MAX_GGUF_UPLOAD_BYTES:
        await file.close()
        raise HTTPException(
            status_code=413, detail="GGUF file must be between 8 bytes and 8 GiB"
        )
    await file.seek(0)
    magic = await file.read(4)
    if magic != b"GGUF":
        await file.close()
        raise HTTPException(
            status_code=422, detail="The uploaded file does not have a GGUF header"
        )
    await file.seek(0)
    if _model_download_lock.locked():
        await file.close()
        raise HTTPException(
            status_code=409,
            detail="A local model download or upload is already in progress",
        )
    await _model_download_lock.acquire()

    async def event_source() -> AsyncIterator[dict[str, str]]:
        path = local_model_provider.model_path
        partial_path = path.with_suffix(path.suffix + ".partial")
        copied = 0
        try:
            path.parent.mkdir(parents=True, exist_ok=True)
            if path.exists():
                yield {
                    "data": json.dumps(
                        {
                            "type": "error",
                            "message": "A local model already exists; remove it before replacing it.",
                        }
                    )
                }
                return
            if shutil.disk_usage(path.parent).free < total + 64 * 1024 * 1024:
                yield {
                    "data": json.dumps(
                        {
                            "type": "error",
                            "message": "Not enough free disk space for the uploaded model.",
                        }
                    )
                }
                return
            with partial_path.open("wb") as output:
                while chunk := await file.read(1024 * 1024):
                    await asyncio.to_thread(output.write, chunk)
                    copied += len(chunk)
                    yield {
                        "data": json.dumps(
                            {
                                "type": "progress",
                                "downloaded_bytes": copied,
                                "total_bytes": total,
                                "percent": round(copied * 100 / total, 2),
                            }
                        )
                    }
            await asyncio.to_thread(os.replace, partial_path, path)
            yield {
                "data": json.dumps(
                    {
                        "type": "done",
                        "path": str(path),
                        "downloaded_bytes": copied,
                        "total_bytes": total,
                        "percent": 100,
                    }
                )
            }
            yield {"data": "[DONE]"}
        except asyncio.CancelledError:
            partial_path.unlink(missing_ok=True)
            raise
        except Exception as exc:  # noqa: BLE001 - sanitize upload failures into a safe SSE error
            partial_path.unlink(missing_ok=True)
            message = (
                f"Could not install GGUF ({exc.__class__.__name__})"
                if isinstance(exc, OSError)
                else "Could not install the uploaded GGUF"
            )
            yield {"data": json.dumps({"type": "error", "message": message})}
        finally:
            await file.close()
            _model_download_lock.release()

    return EventSourceResponse(event_source(), ping=15)
