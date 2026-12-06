"""Document upload, local indexing, hybrid search, and collection APIs."""

from __future__ import annotations

from fastapi import APIRouter, File, Form, HTTPException, Query, UploadFile

from meshpilot.api.schemas import (
    DocumentCollectionsResponse,
    DocumentDeleteResponse,
    DocumentListResponse,
    DocumentResponse,
    DocumentSearchRequest,
    DocumentSearchResponse,
    RAGStatusResponse,
)
from meshpilot.rag.service import RAGService, rag_service

router = APIRouter(tags=["files"])


@router.post("/files/upload", response_model=DocumentResponse)
async def upload_file(
    file: UploadFile = File(...),
    collection: str = Form(default="default", max_length=64),
) -> DocumentResponse:
    """Parse and index a supported document; the original upload is not retained."""
    try:
        if not file.filename:
            raise HTTPException(status_code=422, detail="A filename is required")
        content = await file.read(RAGService.max_document_bytes + 1)
        if len(content) > RAGService.max_document_bytes:
            raise HTTPException(status_code=413, detail="Document exceeds the 15 MiB upload limit")
        document = await rag_service.ingest(
            file.filename,
            content,
            mime_type=file.content_type,
            collection=collection,
        )
        return DocumentResponse(**document)
    except ValueError as exc:
        raise HTTPException(status_code=422, detail=str(exc)) from exc
    finally:
        await file.close()


@router.get("/files", response_model=DocumentListResponse)
async def list_files(collection: str | None = Query(default=None, max_length=64)) -> DocumentListResponse:
    try:
        return DocumentListResponse(documents=await rag_service.list_documents(collection))
    except ValueError as exc:
        raise HTTPException(status_code=422, detail=str(exc)) from exc


@router.get("/files/collections", response_model=DocumentCollectionsResponse)
async def list_collections() -> DocumentCollectionsResponse:
    return DocumentCollectionsResponse(collections=await rag_service.list_collections())


@router.get("/files/status", response_model=RAGStatusResponse)
async def rag_status() -> RAGStatusResponse:
    return RAGStatusResponse(**(await rag_service.status()))


@router.post("/files/search", response_model=DocumentSearchResponse)
async def search_documents(payload: DocumentSearchRequest) -> DocumentSearchResponse:
    try:
        results = await rag_service.retrieve(payload.query, collection=payload.collection, top_k=payload.top_k)
    except ValueError as exc:
        raise HTTPException(status_code=422, detail=str(exc)) from exc
    status = await rag_service.status()
    return DocumentSearchResponse(results=results, semantic_model_loaded=status["semantic_model_loaded"])


@router.delete("/files/{document_id}", response_model=DocumentDeleteResponse)
async def delete_file(document_id: str) -> DocumentDeleteResponse:
    deleted = await rag_service.delete_document(document_id)
    if not deleted:
        raise HTTPException(status_code=404, detail="Document was not found")
    return DocumentDeleteResponse(deleted=True, id=document_id)
