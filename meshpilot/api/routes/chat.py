"""Persistent chat routes, SSE streaming, regeneration, and cancellation."""

from __future__ import annotations

import asyncio
import json
import uuid
from collections.abc import AsyncIterator
from typing import Any

from fastapi import APIRouter, HTTPException
from sse_starlette.sse import EventSourceResponse

from meshpilot.api.schemas import (
    ChatDeleteResponse,
    ChatDetail,
    ChatListResponse,
    ChatRegenerateRequest,
    ChatRequest,
    ChatResponse,
    ChatStopRequest,
    ChatSummary,
    ChatUpdate,
    MessageResponse,
)
from meshpilot.chat.context import context_manager
from meshpilot.chat.service import ChatNotFoundError, ChatService
from meshpilot.llm.router import AllProvidersFailed, llm_router

router = APIRouter(tags=["chat"])
chat_service = ChatService(router=llm_router)
active_streams: dict[str, asyncio.Event] = {}


def _messages_for_model(history: list[dict[str, Any]]) -> list[dict[str, str]]:
    return [{"role": row["role"], "content": row["content"]} for row in history]


async def _prepare_chat(payload: ChatRequest) -> tuple[str, dict[str, Any], bool, list[dict[str, Any]]]:
    if payload.messages[-1].role != "user":
        raise HTTPException(status_code=422, detail="The last chat message must be from the user")
    chat = await chat_service.create_chat() if payload.chat_id is None else None
    chat_id = chat["id"] if chat is not None else payload.chat_id
    try:
        history = await chat_service.get_history(chat_id)
    except ChatNotFoundError as exc:
        raise HTTPException(status_code=404, detail=str(exc)) from exc

    if payload.edit_from_message_id:
        try:
            await chat_service.truncate_from(chat_id, payload.edit_from_message_id)
        except ChatNotFoundError as exc:
            raise HTTPException(status_code=404, detail=str(exc)) from exc
        history = await chat_service.get_history(chat_id)

    first_user_message = not any(item["role"] == "user" for item in history)
    user_message = await chat_service.add_message(
        chat_id,
        "user",
        payload.messages[-1].content,
    )
    history = await chat_service.get_history(chat_id)
    return chat_id, user_message, first_user_message, history


async def _title_if_first(chat_id: str, first_user_message: bool, content: str) -> None:
    if first_user_message:
        await chat_service.auto_title(chat_id, content)


@router.post("/chat", response_model=ChatResponse)
async def chat(payload: ChatRequest) -> ChatResponse:
    chat_id, user_message, first_user_message, history = await _prepare_chat(payload)
    messages = context_manager.fit(_messages_for_model(history))
    try:
        response = await llm_router.complete(messages, model=payload.model, max_tokens=payload.max_tokens)
    except AllProvidersFailed as exc:
        raise HTTPException(status_code=503, detail=str(exc)) from exc
    saved = await chat_service.add_message(
        chat_id,
        "assistant",
        response["content"],
        provider=response["provider"],
        model=response["model"],
        tokens_in=response["tokens_in"],
        tokens_out=response["tokens_out"],
        latency_ms=response["latency_ms"],
    )
    await _title_if_first(chat_id, first_user_message, user_message["content"])
    return ChatResponse(chat_id=chat_id, message_id=saved["id"], **response)


@router.post("/chat/stream")
async def chat_stream(payload: ChatRequest) -> EventSourceResponse:
    request_id = payload.request_id or str(uuid.uuid4())
    if request_id in active_streams:
        raise HTTPException(status_code=409, detail="A stream with this request_id is already active")
    chat_id, user_message, first_user_message, history = await _prepare_chat(payload)
    cancel_event = asyncio.Event()
    active_streams[request_id] = cancel_event
    messages = context_manager.fit(_messages_for_model(history))

    async def event_source() -> AsyncIterator[dict[str, str]]:
        content: list[str] = []
        try:
            yield {"data": json.dumps({"type": "chat", "chat_id": chat_id, "request_id": request_id})}
            yield {"data": json.dumps({"type": "user_saved", "message": user_message})}
            async for event in llm_router.events(
                messages,
                model=payload.model,
                stream=True,
                max_tokens=payload.max_tokens,
                cancel_event=cancel_event,
            ):
                if event["type"] == "token":
                    content.append(event["content"])
                elif event["type"] == "error" and event.get("reset"):
                    content.clear()
                elif event["type"] == "done":
                    if content:
                        usage = event.get("usage", {})
                        saved = await chat_service.add_message(
                            chat_id,
                            "assistant",
                            "".join(content),
                            provider=usage.get("provider"),
                            model=usage.get("model"),
                            tokens_in=usage.get("tokens_in"),
                            tokens_out=usage.get("tokens_out"),
                            latency_ms=usage.get("latency_ms"),
                        )
                        event["message_id"] = saved["id"]
                        await _title_if_first(chat_id, first_user_message, user_message["content"])
                yield {"data": json.dumps(event, ensure_ascii=False)}
            yield {"data": "[DONE]"}
        finally:
            active_streams.pop(request_id, None)

    return EventSourceResponse(event_source(), ping=15)


@router.post("/chat/stop")
async def chat_stop(payload: ChatStopRequest) -> dict[str, bool | str]:
    cancel_event = active_streams.get(payload.request_id)
    if cancel_event is None:
        return {"stopped": False, "request_id": payload.request_id}
    cancel_event.set()
    return {"stopped": True, "request_id": payload.request_id}


@router.post("/chat/regenerate", response_model=ChatResponse)
async def chat_regenerate(payload: ChatRegenerateRequest) -> ChatResponse:
    try:
        chat = await chat_service.get_chat(payload.chat_id)
    except ChatNotFoundError as exc:
        raise HTTPException(status_code=404, detail=str(exc)) from exc
    history = chat["messages"]
    if not history or history[-1]["role"] != "assistant":
        raise HTTPException(status_code=409, detail="The chat has no assistant response to regenerate")
    previous_assistant = history[-1]
    prompt = context_manager.fit(_messages_for_model(history[:-1]))
    if not prompt:
        raise HTTPException(status_code=409, detail="There is no user message to regenerate")
    try:
        response = await llm_router.complete(prompt, model=payload.model, max_tokens=payload.max_tokens)
    except AllProvidersFailed as exc:
        raise HTTPException(status_code=503, detail=str(exc)) from exc
    await chat_service.delete_message(payload.chat_id, previous_assistant["id"])
    saved = await chat_service.add_message(
        payload.chat_id,
        "assistant",
        response["content"],
        provider=response["provider"],
        model=response["model"],
        tokens_in=response["tokens_in"],
        tokens_out=response["tokens_out"],
        latency_ms=response["latency_ms"],
    )
    return ChatResponse(chat_id=payload.chat_id, message_id=saved["id"], **response)


@router.get("/chats", response_model=ChatListResponse)
async def list_chats() -> ChatListResponse:
    return ChatListResponse(chats=await chat_service.list_chats())


@router.post("/chats", response_model=ChatSummary)
async def create_chat() -> ChatSummary:
    return ChatSummary(**(await chat_service.create_chat()))


@router.get("/chats/{chat_id}", response_model=ChatDetail)
async def get_chat(chat_id: str) -> ChatDetail:
    try:
        return ChatDetail(**(await chat_service.get_chat(chat_id)))
    except ChatNotFoundError as exc:
        raise HTTPException(status_code=404, detail=str(exc)) from exc


@router.put("/chats/{chat_id}", response_model=ChatSummary)
async def update_chat(chat_id: str, payload: ChatUpdate) -> ChatSummary:
    try:
        return ChatSummary(**(await chat_service.update_title(chat_id, payload.title)))
    except ChatNotFoundError as exc:
        raise HTTPException(status_code=404, detail=str(exc)) from exc
    except ValueError as exc:
        raise HTTPException(status_code=422, detail=str(exc)) from exc


@router.delete("/chats/{chat_id}", response_model=ChatDeleteResponse)
async def delete_chat(chat_id: str) -> ChatDeleteResponse:
    deleted = await chat_service.delete_chat(chat_id)
    if not deleted:
        raise HTTPException(status_code=404, detail="Chat was not found")
    return ChatDeleteResponse(deleted=True, id=chat_id)
