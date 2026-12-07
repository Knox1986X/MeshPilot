"""Phase 2 route, provider, keyring, and failover tests."""

from __future__ import annotations

import asyncio
from collections.abc import AsyncGenerator, Iterator
from pathlib import Path
from typing import Any

import pytest
from fastapi.testclient import TestClient

from meshpilot.api.app import app
from meshpilot.api.routes import chat as chat_route
from meshpilot.api.routes import models as models_route
from meshpilot.api.routes import settings as settings_route
from meshpilot.chat.service import ChatService
from meshpilot.db.database import Database
from meshpilot.llm.base import LLMProvider, ProviderError
from meshpilot.llm.providers.google import GoogleProvider
from meshpilot.llm.providers.groq import GroqProvider
from meshpilot.llm.router import AllProvidersFailed, LLMRouter


class FakeRouter:
    def available_models(self) -> list[dict[str, Any]]:
        return [{"provider": "google", "models": ["gemini-test"], "configured": True}]

    async def health(self) -> list[dict[str, Any]]:
        return [{"provider": "google", "status": "ok", "configured": True}]

    async def complete(self, messages: list[dict[str, str]], **kwargs: Any) -> dict[str, Any]:
        return {
            "content": "Hello from a fake model.",
            "provider": "google",
            "model": "gemini-test",
            "tokens_in": 2,
            "tokens_out": 5,
            "latency_ms": 12,
        }

    async def events(self, messages: list[dict[str, str]], **kwargs: Any) -> AsyncGenerator[dict[str, Any], None]:
        yield {"type": "token", "content": "Streamed "}
        yield {"type": "token", "content": "reply."}
        yield {"type": "done", "usage": {
            "tokens_in": 2,
            "tokens_out": 3,
            "latency_ms": 8,
            "provider": "google",
            "model": "gemini-test",
        }}


@pytest.fixture(autouse=True)
def isolated_chat_database(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    db = Database(tmp_path / "phase2-chat.db")
    asyncio.run(db.initialize())
    monkeypatch.setattr(chat_route, "chat_service", ChatService(db=db, router=FakeRouter()))


@pytest.fixture
def client() -> Iterator[TestClient]:
    with TestClient(app) as test_client:
        yield test_client


def test_chat_returns_full_response(client: TestClient, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(chat_route, "llm_router", FakeRouter())
    response = client.post("/api/chat", json={"messages": [{"role": "user", "content": "Hi"}]})
    assert response.status_code == 200
    assert response.json()["content"] == "Hello from a fake model."
    assert response.json()["provider"] == "google"


def test_chat_stream_emits_sse_events(client: TestClient, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(chat_route, "llm_router", FakeRouter())
    response = client.post("/api/chat/stream", json={"messages": [{"role": "user", "content": "Hi"}]})
    assert response.status_code == 200
    assert '"type": "token"' in response.text
    assert '"type": "done"' in response.text
    assert "data: [DONE]" in response.text


def test_models_lists_provider_models(client: TestClient, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(models_route, "llm_router", FakeRouter())
    response = client.get("/api/models")
    assert response.status_code == 200
    assert response.json()["providers"][0]["models"] == ["gemini-test"]


def test_provider_health_returns_status(client: TestClient, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr(models_route, "llm_router", FakeRouter())
    response = client.get("/api/providers/health")
    assert response.status_code == 200
    assert response.json()["providers"][0]["status"] == "ok"


def test_get_settings_returns_only_secret_presence(
    client: TestClient, monkeypatch: pytest.MonkeyPatch
) -> None:
    secrets = {"google_api_key": "do-not-return-this", "groq_api_key": None}
    monkeypatch.setattr(settings_route, "get_secret", lambda key: secrets.get(key))
    response = client.get("/api/settings")
    assert response.status_code == 200
    assert response.json()["google_api_key"] == {"is_set": True}
    assert response.json()["groq_api_key"] == {"is_set": False}
    assert response.json()["openrouter_api_key"] == {"is_set": False}
    assert "do-not-return-this" not in response.text


def test_put_settings_saves_and_removes_secrets(
    client: TestClient, monkeypatch: pytest.MonkeyPatch
) -> None:
    secrets: dict[str, str] = {}
    monkeypatch.setattr(settings_route, "get_secret", lambda key: secrets.get(key))
    monkeypatch.setattr(settings_route, "set_secret", lambda key, value: secrets.__setitem__(key, value))
    monkeypatch.setattr(settings_route, "delete_secret", lambda key: secrets.pop(key, None))

    saved = client.put("/api/settings", json={"google_api_key": "test-secret"})
    assert saved.status_code == 200
    assert saved.json()["google_api_key"]["is_set"] is True
    assert "test-secret" not in saved.text
    assert secrets["google_api_key"] == "test-secret"

    removed = client.put("/api/settings", json={"google_api_key": ""})
    assert removed.status_code == 200
    assert removed.json()["google_api_key"]["is_set"] is False
    assert not secrets


def test_chat_returns_503_when_all_providers_are_unconfigured(
    client: TestClient, monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    provider = FakeProvider("disabled", configured=False)
    db = Database(tmp_path / "disabled.db")
    router = LLMRouter(db=db, providers=[provider])
    asyncio.run(db.initialize())
    monkeypatch.setattr(chat_route, "llm_router", router)
    response = client.post("/api/chat", json={"messages": [{"role": "user", "content": "Hi"}]})
    assert response.status_code == 503
    assert "No configured" in response.json()["detail"]


def test_chat_request_validates_roles(client: TestClient) -> None:
    response = client.post("/api/chat", json={"messages": [{"role": "root", "content": "no"}]})
    assert response.status_code == 422


def test_google_message_conversion_and_response_extraction() -> None:
    system, contents = GoogleProvider._convert_messages([
        {"role": "system", "content": "Be helpful."},
        {"role": "user", "content": "Hello"},
        {"role": "assistant", "content": "Hi"},
    ])
    assert system == {"parts": [{"text": "Be helpful."}]}
    assert contents[1]["role"] == "model"
    assert GoogleProvider._extract_text('{"candidates":[{"content":{"parts":[{"text":"works"}]}}]}') == "works"


def test_google_model_catalog_keeps_generation_models_and_prefers_recommended_flash_lite() -> None:
    models = GoogleProvider._parse_model_list({"models": [
        {"name": "models/gemini-2.5-flash", "supportedGenerationMethods": ["generateContent"]},
        {"name": "models/gemini-3.5-flash-lite", "supportedGenerationMethods": ["generateContent"]},
        {"name": "models/text-embedding", "supportedGenerationMethods": ["embedContent"]},
        {"name": "models/gemini-preview", "supportedGenerationMethods": []},
    ]})
    assert models == ["gemini-2.5-flash", "gemini-3.5-flash-lite"]
    assert GoogleProvider._preferred_model(models) == "gemini-3.5-flash-lite"


def test_groq_response_extraction() -> None:
    delta = '{"choices":[{"delta":{"content":"chunk"}}]}'
    full = '{"choices":[{"message":{"content":"complete"}}]}'
    assert GroqProvider._extract_delta(delta) == "chunk"
    assert GroqProvider._extract_delta(full, full_response=True) == "complete"


class FakeProvider(LLMProvider):
    def __init__(self, name: str, *, fail: bool = False, configured: bool = True) -> None:
        self.name = name
        self.secret_name = f"{name}_key"
        self.default_model = f"{name}-model"
        self.fail = fail
        self.configured = configured
        self.calls = 0
        self.requested_models: list[str] = []

    def is_configured(self) -> bool:
        return self.configured

    def available_models(self) -> list[str]:
        return [self.default_model]

    async def chat(
        self,
        messages: list[dict[str, str]],
        model: str,
        stream: bool,
        **kwargs: Any,
    ) -> AsyncGenerator[str, None]:
        self.calls += 1
        self.requested_models.append(model)
        if self.fail:
            raise ProviderError(self.name, "simulated temporary outage")
        yield "fallback response"

    async def health_check(self) -> bool:
        return not self.fail


def test_router_retries_marks_degraded_and_fails_over(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    async def no_wait(_seconds: float) -> None:
        return None

    monkeypatch.setattr("meshpilot.llm.router.asyncio.sleep", no_wait)
    db = Database(tmp_path / "router.db")
    first = FakeProvider("first", fail=True)
    second = FakeProvider("second")
    router = LLMRouter(db=db, providers=[first, second])

    async def run() -> dict[str, Any]:
        await db.initialize()
        return await router.complete([{"role": "user", "content": "hello"}])

    response = asyncio.run(run())
    assert first.calls == 3
    assert second.calls == 1
    assert response["provider"] == "second"
    assert response["content"] == "fallback response"

    async def read_health() -> list[dict[str, Any]]:
        return await router.health()

    health = asyncio.run(read_health())
    assert health[0]["status"] == "degraded"
    assert health[1]["status"] == "ok"


def test_router_rejects_unconfigured_provider(tmp_path: Path) -> None:
    db = Database(tmp_path / "no-provider.db")
    provider = FakeProvider("disabled", configured=False)
    router = LLMRouter(db=db, providers=[provider])

    async def run() -> None:
        await db.initialize()
        with pytest.raises(AllProvidersFailed, match="disabled: API key is not configured"):
            await router.complete([{"role": "user", "content": "hello"}])

    asyncio.run(run())


def test_groq_model_catalog_filters_inactive_and_non_chat_models() -> None:
    models = GroqProvider._parse_model_list({"data": [
        {"id": "llama-live", "active": True},
        {"id": "llama-retired", "active": False},
        {"id": "whisper-large-v3", "active": True},
        {"id": "embed-model", "active": True},
    ]})
    assert models == ["llama-live"]


def test_router_surfaces_provider_failure_reason(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    async def no_wait(_seconds: float) -> None:
        return None

    monkeypatch.setattr("meshpilot.llm.router.asyncio.sleep", no_wait)
    db = Database(tmp_path / "provider-error.db")
    provider = FakeProvider("groq", fail=True)
    router = LLMRouter(db=db, providers=[provider])

    async def run() -> None:
        await db.initialize()
        with pytest.raises(AllProvidersFailed, match="groq: simulated temporary outage"):
            await router.complete([{"role": "user", "content": "hello"}])

    asyncio.run(run())


def test_router_falls_back_to_default_when_requested_model_is_unavailable(tmp_path: Path) -> None:
    db = Database(tmp_path / "retired-model.db")
    provider = FakeProvider("groq")
    router = LLMRouter(db=db, providers=[provider])

    async def run() -> dict[str, Any]:
        await db.initialize()
        return await router.complete(
            [{"role": "user", "content": "hello"}], model="groq:retired-model"
        )

    result = asyncio.run(run())
    assert provider.requested_models == ["groq-model"]
    assert result["model"] == "groq-model"
