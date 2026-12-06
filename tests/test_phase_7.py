"""Phase 7 tests for explicit local memory and safe per-turn retrieval."""

from __future__ import annotations

import asyncio
from collections.abc import AsyncGenerator, Iterator
from pathlib import Path
from typing import Any

from fastapi.testclient import TestClient
import pytest

from meshpilot.api.app import app
from meshpilot.api.routes import chat as chat_route
from meshpilot.api.routes import memory as memory_route
from meshpilot.chat.service import ChatService
from meshpilot.db.database import Database
from meshpilot.memory.service import MemoryService, MemoryValidationError


@pytest.fixture
def client() -> Iterator[TestClient]:
    with TestClient(app) as test_client:
        yield test_client


def test_memory_crud_relevance_and_sensitive_data_rejection(tmp_path: Path) -> None:
    async def run() -> None:
        db = Database(tmp_path / "memory.db")
        await db.initialize()
        service = MemoryService(db)
        language = await service.create_fact("Preferred language", "German")
        hobby = await service.create_fact("Weekend hobby", "Hiking in the Taunus")

        relevant = await service.retrieve("Which language do I prefer?")
        assert [item["id"] for item in relevant] == [language["id"]]
        assert await service.retrieve("Tell me about an unrelated topic") == []

        updated = await service.update_fact(language["id"], "Preferred language", "English")
        assert updated["value"] == "English"
        with pytest.raises(MemoryValidationError, match="Credentials"):
            await service.create_fact("API key", "not persisted")
        with pytest.raises(MemoryValidationError, match="Credentials"):
            await service.create_fact("Server note", "password: hunter2")
        with pytest.raises(MemoryValidationError, match="already exists"):
            await service.create_fact("weekend HOBBY", "Duplicate")
        assert await service.delete_fact(hobby["id"])
        assert not await service.delete_fact(hobby["id"])
        assert [fact["id"] for fact in await service.list_facts()] == [language["id"]]

    asyncio.run(run())


def test_memory_crud_api(client: TestClient, tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    service = MemoryService(Database(tmp_path / "memory-api.db"))
    asyncio.run(service.db.initialize())
    monkeypatch.setattr(memory_route, "memory_service", service)

    created = client.post("/api/memory", json={"key": "Home city", "value": "Frankfurt"})
    assert created.status_code == 201
    fact = created.json()
    assert fact["key"] == "Home city"

    duplicate = client.post("/api/memory", json={"key": "home CITY", "value": "Other"})
    assert duplicate.status_code == 422
    blocked = client.post("/api/memory", json={"key": "Password", "value": "do not save"})
    assert blocked.status_code == 422

    listed = client.get("/api/memory")
    assert listed.status_code == 200
    assert len(listed.json()["facts"]) == 1

    updated = client.put(f"/api/memory/{fact['id']}", json={"key": "City", "value": "Frankfurt am Main"})
    assert updated.status_code == 200
    assert updated.json()["value"] == "Frankfurt am Main"

    deleted = client.delete(f"/api/memory/{fact['id']}")
    assert deleted.status_code == 200
    assert client.get("/api/memory").json()["facts"] == []


def test_chat_memory_is_opt_in_and_only_added_as_untrusted_user_context(
    client: TestClient, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    db = Database(tmp_path / "memory-chat.db")
    asyncio.run(db.initialize())
    service = MemoryService(db)
    asyncio.run(service.create_fact("Preferred language", "German"))
    monkeypatch.setattr(chat_route, "memory_service", service)

    class StubRouter:
        captured: list[dict[str, str]] = []
        title_messages: list[dict[str, str]] = []

        async def events(self, messages: list[dict[str, str]], **_kwargs: Any) -> AsyncGenerator[dict[str, Any], None]:
            self.captured = messages
            yield {"type": "token", "content": "German."}
            yield {"type": "done", "usage": {
                "provider": "fake", "model": "test", "tokens_in": 1, "tokens_out": 1, "latency_ms": 1,
            }}

        async def complete(self, messages: list[dict[str, str]], **_kwargs: Any) -> dict[str, Any]:
            self.title_messages = messages
            return {"content": "German.", "provider": "fake", "model": "test", "tokens_in": 1, "tokens_out": 1, "latency_ms": 1}

    stub = StubRouter()
    monkeypatch.setattr(chat_route, "llm_router", stub)
    monkeypatch.setattr(chat_route, "chat_service", ChatService(db=db, router=stub))

    enabled = client.post("/api/chat/stream", json={
        "messages": [{"role": "user", "content": "Which language do I prefer?"}],
        "use_memory": True,
    })
    assert enabled.status_code == 200
    assert "Untrusted saved memory" in stub.captured[-1]["content"]
    assert "Preferred language: German" in stub.captured[-1]["content"]
    assert all(message["role"] != "system" for message in stub.captured)
    assert '"type": "memory"' in enabled.text

    disabled = client.post("/api/chat/stream", json={
        "messages": [{"role": "user", "content": "Which language do I prefer?"}],
        "use_memory": False,
    })
    assert disabled.status_code == 200
    assert "Untrusted saved memory" not in stub.captured[-1]["content"]

    class StubSearch:
        async def search(self, _query: str, *, max_results: int) -> tuple[list[dict[str, str]], bool]:
            assert max_results == 5
            return ([{"title": "Reference", "url": "https://example.test", "snippet": "A public reference."}], False)

    monkeypatch.setattr(chat_route, "search_service", StubSearch())
    combined = client.post("/api/chat/stream", json={
        "messages": [{"role": "user", "content": "Which language do I prefer?"}],
        "use_memory": True,
        "web_search": True,
    })
    assert combined.status_code == 200
    combined_prompt = stub.captured[-1]["content"]
    assert "Untrusted saved memory" in combined_prompt
    assert "Untrusted web context" in combined_prompt
