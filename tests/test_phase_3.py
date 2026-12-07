"""Phase 3 persistence, routing, context, and cancellation coverage."""

from __future__ import annotations

import asyncio
from collections.abc import AsyncGenerator, Iterator
from pathlib import Path
from typing import Any

import pytest
from fastapi.testclient import TestClient

from meshpilot.api.app import app
from meshpilot.api.routes import chat as chat_route
from meshpilot.chat.context import ContextManager
from meshpilot.chat.service import ChatService
from meshpilot.db.database import Database
from meshpilot.llm.base import LLMProvider
from meshpilot.llm.router import LLMRouter


class StubLLMRouter:
    def __init__(self) -> None:
        self.calls: list[tuple[list[dict[str, str]], dict[str, Any]]] = []
        self.generated = 0

    async def complete(self, messages: list[dict[str, str]], **kwargs: Any) -> dict[str, Any]:
        self.calls.append((messages, kwargs))
        self.generated += 1
        is_title = any("title" in message["content"].lower() for message in messages)
        content = "A Simple Five Word Title" if is_title else f"Assistant reply {self.generated}"
        return {
            "content": content,
            "provider": "google",
            "model": "gemini-2.5-flash",
            "tokens_in": 3,
            "tokens_out": 4,
            "latency_ms": 15,
        }

    async def events(self, messages: list[dict[str, str]], **kwargs: Any) -> AsyncGenerator[dict[str, Any], None]:
        yield {"type": "token", "content": "Streamed "}
        yield {"type": "token", "content": "answer."}
        yield {"type": "done", "usage": {
            "tokens_in": 4,
            "tokens_out": 3,
            "latency_ms": 11,
            "provider": "groq",
            "model": "llama-test",
        }}


@pytest.fixture
def phase3_service(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> ChatService:
    db = Database(tmp_path / "phase3.db")
    asyncio.run(db.initialize())
    fake_router = StubLLMRouter()
    service = ChatService(db=db, router=fake_router)  # type: ignore[arg-type]
    monkeypatch.setattr(chat_route, "chat_service", service)
    monkeypatch.setattr(chat_route, "llm_router", fake_router)
    return service


@pytest.fixture
def client() -> Iterator[TestClient]:
    with TestClient(app) as test_client:
        yield test_client


def test_create_chat_route(client: TestClient, phase3_service: ChatService) -> None:
    response = client.post("/api/chats")
    assert response.status_code == 200
    assert response.json()["title"] == "New Chat"
    assert response.json()["id"]


def test_list_chats_route(client: TestClient, phase3_service: ChatService) -> None:
    created = asyncio.run(phase3_service.create_chat("Saved chat"))
    response = client.get("/api/chats")
    assert response.status_code == 200
    assert response.json()["chats"][0]["id"] == created["id"]


def test_get_chat_route_includes_messages(client: TestClient, phase3_service: ChatService) -> None:
    chat = asyncio.run(phase3_service.create_chat())
    asyncio.run(phase3_service.add_message(chat["id"], "user", "Keep this message"))
    response = client.get(f"/api/chats/{chat['id']}")
    assert response.status_code == 200
    assert response.json()["messages"][0]["content"] == "Keep this message"


def test_update_chat_route_changes_title(client: TestClient, phase3_service: ChatService) -> None:
    chat = asyncio.run(phase3_service.create_chat())
    response = client.put(f"/api/chats/{chat['id']}", json={"title": "Updated title"})
    assert response.status_code == 200
    assert response.json()["title"] == "Updated title"


def test_delete_chat_route_cascades_messages(client: TestClient, phase3_service: ChatService) -> None:
    chat = asyncio.run(phase3_service.create_chat())
    asyncio.run(phase3_service.add_message(chat["id"], "user", "Delete me"))
    response = client.delete(f"/api/chats/{chat['id']}")
    assert response.status_code == 200
    assert response.json() == {"deleted": True, "id": chat["id"]}
    assert client.get(f"/api/chats/{chat['id']}").status_code == 404


def test_chat_route_saves_user_and_assistant_and_autotitles(
    client: TestClient, phase3_service: ChatService
) -> None:
    response = client.post("/api/chat", json={"messages": [{"role": "user", "content": "Tell me about stars"}]})
    assert response.status_code == 200
    body = response.json()
    assert body["chat_id"]
    assert body["message_id"]
    chat = asyncio.run(phase3_service.get_chat(body["chat_id"]))
    assert [message["role"] for message in chat["messages"]] == ["user", "assistant"]
    assert chat["title"] == "A Simple Five Word Title"


def test_stream_route_persists_messages(client: TestClient, phase3_service: ChatService) -> None:
    chat = asyncio.run(phase3_service.create_chat())
    response = client.post(
        "/api/chat/stream",
        json={"chat_id": chat["id"], "request_id": "stream-1", "messages": [{"role": "user", "content": "Stream this"}]},
    )
    assert response.status_code == 200
    assert '"type": "user_saved"' in response.text
    assert "data: [DONE]" in response.text
    saved = asyncio.run(phase3_service.get_chat(chat["id"]))
    assert [message["role"] for message in saved["messages"]] == ["user", "assistant"]
    assert saved["messages"][-1]["content"] == "Streamed answer."


def test_editing_user_message_truncates_later_history(
    client: TestClient, phase3_service: ChatService
) -> None:
    chat = asyncio.run(phase3_service.create_chat())
    first = asyncio.run(phase3_service.add_message(chat["id"], "user", "First question"))
    asyncio.run(phase3_service.add_message(chat["id"], "assistant", "First answer"))
    asyncio.run(phase3_service.add_message(chat["id"], "user", "Old follow-up"))
    response = client.post(
        "/api/chat",
        json={
            "chat_id": chat["id"],
            "edit_from_message_id": first["id"],
            "messages": [{"role": "user", "content": "Replacement question"}],
        },
    )
    assert response.status_code == 200
    saved = asyncio.run(phase3_service.get_chat(chat["id"]))
    assert [row["content"] for row in saved["messages"]] == [
        "Replacement question",
        "Assistant reply 1",
    ]


def test_regenerate_route_replaces_last_assistant(
    client: TestClient, phase3_service: ChatService
) -> None:
    chat = asyncio.run(phase3_service.create_chat("A title"))
    asyncio.run(phase3_service.add_message(chat["id"], "user", "Question"))
    old = asyncio.run(phase3_service.add_message(chat["id"], "assistant", "Old answer"))
    response = client.post("/api/chat/regenerate", json={"chat_id": chat["id"]})
    assert response.status_code == 200
    saved = asyncio.run(phase3_service.get_chat(chat["id"]))
    assert len(saved["messages"]) == 2
    assert saved["messages"][-1]["id"] != old["id"]
    assert saved["messages"][-1]["content"] == "Assistant reply 1"


def test_stop_route_sets_stream_cancellation_event(client: TestClient) -> None:
    event = asyncio.Event()
    chat_route.active_streams["stop-me"] = event
    response = client.post("/api/chat/stop", json={"request_id": "stop-me"})
    assert response.status_code == 200
    assert response.json() == {"stopped": True, "request_id": "stop-me"}
    assert event.is_set()
    chat_route.active_streams.pop("stop-me", None)


def test_chat_deep_link_serves_spa_index_without_caching_html(client: TestClient) -> None:
    response = client.get("/chat/new")
    assert response.status_code == 200
    assert "MeshPilot" in response.text
    assert response.headers["cache-control"] == "no-store, no-cache, must-revalidate, max-age=0"


def test_context_window_keeps_system_and_latest_user() -> None:
    manager = ContextManager(max_context_tokens=15)
    messages = [
        {"role": "system", "content": "Instructions"},
        {"role": "user", "content": "Old question " * 15},
        {"role": "assistant", "content": "Old answer " * 15},
        {"role": "user", "content": "Latest request"},
    ]
    selected = manager.fit(messages)
    assert selected[0] == messages[0]
    assert selected[-1] == messages[-1]


def test_router_honors_recent_degraded_period(tmp_path: Path) -> None:
    class AvailableProvider(LLMProvider):
        name = "google"
        secret_name = "key"
        default_model = "model"

        def is_configured(self) -> bool:
            return True

        def available_models(self) -> list[str]:
            return [self.default_model]

        async def chat(self, messages: list[dict[str, str]], model: str, stream: bool, **kwargs: Any) -> AsyncGenerator[str, None]:
            yield "ok"

        async def health_check(self) -> bool:
            return True

    db = Database(tmp_path / "degraded.db")
    provider = AvailableProvider()
    router = LLMRouter(db=db, providers=[provider])

    async def run() -> list[dict[str, Any]]:
        await db.initialize()
        await router._set_health("google", "degraded", "temporary")
        return [event async for event in router.events([{"role": "user", "content": "Hi"}])]

    events = asyncio.run(run())
    assert events[0]["type"] == "error"
    assert events[0]["final"] is True


def test_router_stream_can_be_cancelled(tmp_path: Path) -> None:
    class WaitingProvider(LLMProvider):
        name = "google"
        secret_name = "key"
        default_model = "model"

        def __init__(self) -> None:
            self.started = asyncio.Event()
            self.cancelled = False

        def is_configured(self) -> bool:
            return True

        def available_models(self) -> list[str]:
            return [self.default_model]

        async def chat(self, messages: list[dict[str, str]], model: str, stream: bool, **kwargs: Any) -> AsyncGenerator[str, None]:
            self.started.set()
            try:
                await asyncio.Event().wait()
                yield "never"
            except asyncio.CancelledError:
                self.cancelled = True
                raise

        async def health_check(self) -> bool:
            return True

    provider = WaitingProvider()
    db = Database(tmp_path / "cancel.db")
    router = LLMRouter(db=db, providers=[provider])

    async def run() -> list[dict[str, Any]]:
        await db.initialize()
        cancel = asyncio.Event()
        async def collect() -> list[dict[str, Any]]:
            return [event async for event in router.events(
                [{"role": "user", "content": "Wait"}], cancel_event=cancel
            )]
        task = asyncio.create_task(collect())
        await provider.started.wait()
        cancel.set()
        return await task

    events = asyncio.run(run())
    assert provider.cancelled
    assert events[-1]["type"] == "done"
    assert events[-1]["cancelled"] is True
