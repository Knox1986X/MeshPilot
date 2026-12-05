"""Document API route stubs."""

from fastapi import APIRouter, Request

from meshpilot.api.models import StatusResponse

router = APIRouter(tags=["files"])


@router.post("/files/upload", response_model=StatusResponse)
async def upload_file(_request: Request) -> StatusResponse:
    return StatusResponse()


@router.get("/files", response_model=StatusResponse)
async def list_files() -> StatusResponse:
    return StatusResponse()


@router.get("/files/collections", response_model=StatusResponse)
async def list_collections() -> StatusResponse:
    return StatusResponse()


@router.delete("/files/{document_id}", response_model=StatusResponse)
async def delete_file(document_id: str) -> StatusResponse:
    return StatusResponse()
