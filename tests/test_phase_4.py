"""Phase 4 provider failover, secure settings, bridge, and local model tests."""

from __future__ import annotations

import asyncio
from collections.abc import AsyncGenerator, Iterator
from pathlib import Path
from typing import Any

import httpx
import pytest
from fastapi.testclient import TestClient

import meshpilot.local.catalog as model_catalog_module
from meshpilot.api.app import app
from meshpilot.api.routes import models as models_route
from meshpilot.api.routes import settings as settings_route
from meshpilot.arena.bridge import BridgeManager
from meshpilot.db.database import Database
from meshpilot.llm.base import LLMProvider, ProviderError
from meshpilot.llm.providers.arena import ArenaProvider
from meshpilot.llm.providers.openai_compat import OpenAICompatibleProvider
from meshpilot.llm.providers.openrouter import OpenRouterProvider
from meshpilot.llm.router import LLMRouter
from meshpilot.local.catalog import ModelArtifact, ModelCatalog
from meshpilot.local.model import LocalModelProvider


class StubProvider(LLMProvider):
    def __init__(self, name: str, *, available: bool = True) -> None:
        self.name = name
        self.secret_name = f"{name}_key"
        self.default_model = f"{name}-model"
        self.available = available
        self.calls: list[str] = []

    def is_configured(self) -> bool:
        return True

    def available_models(self) -> list[str]:
        return [self.default_model]

    async def is_available(self) -> bool:
        return self.available

    async def health_check(self) -> bool:
        return self.available

    async def chat(
        self, messages: list[dict[str, str]], model: str, stream: bool, **kwargs: Any
    ) -> AsyncGenerator[str, None]:
        self.calls.append(model)
        yield self.name


@pytest.fixture
def client() -> Iterator[TestClient]:
    with TestClient(app) as test_client:
        yield test_client


def test_phase_four_provider_priority_and_selected_provider_keeps_fallback() -> None:
    router = LLMRouter(
        providers=[StubProvider("arena"), StubProvider("google"), StubProvider("groq")]
    )
    ordered, preferred, model = router._provider_order("groq:chosen-model")
    assert preferred == "groq"
    assert model == "chosen-model"
    assert [provider.name for provider in ordered] == ["groq", "arena", "google"]


def test_phase_four_fallback_after_unavailable_provider(tmp_path: Path) -> None:
    async def run() -> None:
        first = StubProvider("arena", available=False)
        second = StubProvider("google")
        router = LLMRouter(
            db=Database(tmp_path / "phase4-fallback.db"), providers=[first, second]
        )
        await router.db.initialize()
        events = [
            event
            async for event in router.events([{"role": "user", "content": "hello"}])
        ]
        assert any(
            event.get("type") == "done" and event["usage"]["provider"] == "google"
            for event in events
        )
        assert first.calls == []
        assert second.calls == ["google-model"]

    asyncio.run(run())


def test_openrouter_filters_only_free_model_ids() -> None:
    provider = OpenRouterProvider()
    models = provider._parse_model_list(
        {
            "data": [
                {"id": "vendor/free-model:free"},
                {"id": "vendor/paid-model"},
            ]
        }
    )
    assert models == ["vendor/free-model:free"]


def test_arena_daily_credit_error_uses_long_cooldown() -> None:
    provider = ArenaProvider()
    response = httpx.Response(
        429,
        json={"error": {"message": "Your daily credits have been exhausted"}},
        request=httpx.Request("POST", "http://localhost/api/v1/chat/completions"),
    )
    with pytest.raises(ProviderError) as error:
        asyncio.run(provider._check_response(response))
    assert error.value.retryable is False
    assert error.value.cooldown_seconds == 3600


def test_openai_stream_content_parser() -> None:
    assert (
        OpenAICompatibleProvider._extract_content(
            '{"choices":[{"delta":{"content":"hello"}}]}', stream=True
        )
        == "hello"
    )


def test_custom_base_url_rejects_credentials(client: TestClient) -> None:
    response = client.put(
        "/api/settings",
        json={"custom_base_url": "https://user:password@example.test/v1"},
    )
    assert response.status_code == 422
    assert "credentials" in response.json()["detail"]


def test_settings_keep_new_keys_in_keyring_and_urls_in_sqlite(
    client: TestClient, monkeypatch: pytest.MonkeyPatch
) -> None:
    secret_store: dict[str, str] = {}
    monkeypatch.setattr(settings_route, "get_secret", lambda key: secret_store.get(key))
    monkeypatch.setattr(
        settings_route,
        "set_secret",
        lambda key, value: secret_store.__setitem__(key, value),
    )
    monkeypatch.setattr(
        settings_route, "delete_secret", lambda key: secret_store.pop(key, None)
    )
    response = client.put(
        "/api/settings",
        json={
            "openrouter_api_key": "private-test-key",
            "ollama_base_url": "http://127.0.0.1:11434/v1",
        },
    )
    assert response.status_code == 200
    assert "private-test-key" not in response.text
    assert secret_store["openrouter_api_key"] == "private-test-key"
    assert response.json()["ollama_base_url"] == "http://127.0.0.1:11434/v1"


def test_settings_remain_readable_when_os_keyring_is_unavailable(
    client: TestClient, monkeypatch: pytest.MonkeyPatch
) -> None:
    def unavailable(_key: str) -> None:
        raise RuntimeError("keyring backend is unavailable")

    monkeypatch.setattr(settings_route, "get_secret", unavailable)
    response = client.get("/api/settings")
    assert response.status_code == 200
    assert response.json()["keyring_available"] is False
    assert response.json()["google_api_key"] == {"is_set": False}


def test_local_model_load_is_lazy_and_uses_cpu_when_gpu_backend_is_unavailable(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    model_path = tmp_path / "qwen.gguf"
    model_path.write_bytes(b"fake")
    provider = LocalModelProvider(model_path)
    assert provider._model is None
    assert provider.is_configured()
    captured: dict[str, Any] = {}

    class FakeLlama:
        def __init__(self, **kwargs: Any) -> None:
            captured.update(kwargs)

    monkeypatch.setitem(
        __import__("sys").modules,
        "llama_cpp",
        type(
            "Module",
            (),
            {
                "Llama": FakeLlama,
                "llama_supports_gpu_offload": staticmethod(lambda: False),
            },
        )(),
    )
    provider._load_model_sync()
    assert captured["n_gpu_layers"] == 0
    assert captured["model_path"] == str(model_path)


def test_local_model_uses_all_gpu_layers_when_cuda_backend_is_available(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    model_path = tmp_path / "qwen.gguf"
    model_path.write_bytes(b"fake")
    provider = LocalModelProvider(model_path)
    captured: dict[str, Any] = {}

    class FakeLlama:
        def __init__(self, **kwargs: Any) -> None:
            captured.update(kwargs)

    monkeypatch.setitem(
        __import__("sys").modules,
        "llama_cpp",
        type(
            "Module",
            (),
            {
                "Llama": FakeLlama,
                "llama_supports_gpu_offload": staticmethod(lambda: True),
            },
        )(),
    )

    provider._load_model_sync()

    assert captured["n_gpu_layers"] == -1
    assert provider.runtime_status()["active_gpu_layers"] == -1


def test_local_model_retries_on_cpu_if_gpu_model_load_fails(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    model_path = tmp_path / "qwen.gguf"
    model_path.write_bytes(b"fake")
    provider = LocalModelProvider(model_path)
    attempted_layers: list[int] = []

    class FakeLlama:
        def __init__(self, **kwargs: Any) -> None:
            attempted_layers.append(kwargs["n_gpu_layers"])
            if kwargs["n_gpu_layers"] == -1:
                raise RuntimeError("out of VRAM")

    monkeypatch.setitem(
        __import__("sys").modules,
        "llama_cpp",
        type(
            "Module",
            (),
            {
                "Llama": FakeLlama,
                "llama_supports_gpu_offload": staticmethod(lambda: True),
            },
        )(),
    )

    provider._load_model_sync()

    assert attempted_layers == [-1, 0]
    assert provider.runtime_status()["active_gpu_layers"] == 0


def test_local_model_download_is_not_started_automatically(tmp_path: Path) -> None:
    provider = LocalModelProvider(tmp_path / "not-downloaded.gguf")
    assert not provider.model_path.exists()
    assert provider._model is None


def test_bridge_only_detects_valid_clone_and_prepares_uvicorn_command(
    tmp_path: Path,
) -> None:
    root = tmp_path / "bridge"
    (root / "src").mkdir(parents=True)
    (root / "src" / "main.py").write_text("app = None", encoding="utf-8")
    manager = BridgeManager()
    manager._clone_candidates = lambda: [root]  # type: ignore[method-assign]
    command = manager._command()
    assert manager.is_installed()
    assert command is not None
    assert command[0][:4] == [command[0][0], "-m", "uvicorn", "src.main:app"]
    assert "--port" in command[0]


def test_local_model_upload_stream_reports_progress_and_installs(
    client: TestClient, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    target = tmp_path / "uploaded.gguf"
    monkeypatch.setattr(models_route.local_model_provider, "model_path", target)
    response = client.post(
        "/api/local/model/upload",
        files={"file": ("small.gguf", b"GGUFmockdata", "application/octet-stream")},
    )
    assert response.status_code == 200
    assert '"type": "progress"' in response.text
    assert '"type": "done"' in response.text
    assert target.read_bytes() == b"GGUFmockdata"


def test_local_model_upload_rejects_invalid_gguf(client: TestClient) -> None:
    response = client.post(
        "/api/local/model/upload",
        files={"file": ("invalid.gguf", b"not-a-model", "application/octet-stream")},
    )
    assert response.status_code == 422


def test_model_catalog_prefers_q4_and_ignores_projector_files() -> None:
    files = [
        {
            "rfilename": "weights/model-Q5_K_M.gguf",
            "size": 700,
            "lfs": {"oid": "a" * 64},
        },
        {
            "rfilename": "weights/model-Q4_K_M.gguf",
            "size": 500,
            "lfs": {"oid": "b" * 64},
        },
        {"rfilename": "mmproj-model-f16.gguf", "size": 200, "lfs": {"oid": "c" * 64}},
        {"rfilename": "config.json", "size": 20},
    ]
    assert ModelCatalog._choose_gguf_files(files, limit=2) == [
        ("weights/model-Q4_K_M.gguf", 500, "b" * 64),
        ("weights/model-Q5_K_M.gguf", 700, "a" * 64),
    ]


def test_model_catalog_blocks_redirects_outside_official_hosts() -> None:
    ModelCatalog._ensure_allowed_url(
        "huggingface", "https://cas-bridge.xethub.hf.co/file"
    )
    ModelCatalog._ensure_allowed_url("modelscope", "https://www.modelscope.cn/path")
    with pytest.raises(ValueError, match="blocked"):
        ModelCatalog._ensure_allowed_url(
            "huggingface", "https://huggingface.co.attacker.example/model"
        )
    with pytest.raises(ValueError, match="blocked"):
        ModelCatalog._ensure_allowed_url("modelscope", "http://modelscope.cn/file")


def test_model_catalog_modelscope_parser_accepts_official_envelope() -> None:
    repos = ModelCatalog._modelscope_repositories(
        {
            "Code": 200,
            "Data": {
                "Models": [
                    {"Path": "Qwen/Qwen3-GGUF", "Revision": "main", "Downloads": "42"},
                ]
            },
        }
    )
    assert repos[0][:2] == ("Qwen/Qwen3-GGUF", "main")
    files = ModelCatalog._modelscope_files(
        {
            "Code": 200,
            "Data": {
                "Files": [
                    {"Path": "qwen3-Q4_K_M.gguf", "Size": 1024, "Sha256": "d" * 64},
                ]
            },
        }
    )
    assert ModelCatalog._choose_gguf_files(files, 1) == [
        ("qwen3-Q4_K_M.gguf", 1024, "d" * 64)
    ]


def test_model_catalog_search_gracefully_degrades_when_one_hub_fails() -> None:
    from meshpilot.local.catalog import SourceIssue

    catalog = ModelCatalog()
    artifact = ModelArtifact(
        source="huggingface",
        repository_id="Qwen/Qwen3-GGUF",
        revision="abc123",
        filename="Qwen3-Q4_K_M.gguf",
        model_name="Qwen3 Q4",
        size_bytes=100,
        sha256="e" * 64,
        downloads=10,
    )

    async def search_hf(_query: str, _limit: int) -> list[ModelArtifact]:
        return [artifact]

    async def search_ms(_query: str, _limit: int) -> list[ModelArtifact]:
        raise httpx.ConnectError("offline")

    catalog._search_huggingface = search_hf  # type: ignore[method-assign]
    catalog._search_modelscope = search_ms  # type: ignore[method-assign]
    results, issues = asyncio.run(catalog.search("Qwen3"))
    assert results == [artifact]
    assert issues == [SourceIssue("modelscope", "Could not reach the model hub")]


def test_model_catalog_download_verifies_gguf_and_sha256(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    import hashlib
    import os

    payload = b"GGUF" + b"trusted test model"
    artifact = ModelArtifact(
        source="huggingface",
        repository_id="Qwen/Qwen3-GGUF",
        revision="abc123",
        filename="Qwen3-Q4_K_M.gguf",
        model_name="Qwen3 Q4",
        size_bytes=len(payload),
        sha256=hashlib.sha256(payload).hexdigest(),
    )

    class FakeResponse:
        status_code = 200

        def __init__(self) -> None:
            self.headers = {"content-length": str(len(payload))}

        def raise_for_status(self) -> None:
            return None

        async def aiter_bytes(
            self, chunk_size: int = 1024
        ) -> AsyncGenerator[bytes, None]:
            yield payload

        async def aclose(self) -> None:
            return None

    catalog = ModelCatalog()

    async def fake_response(_client: Any, _source: str, _url: str) -> FakeResponse:
        return FakeResponse()

    monkeypatch.setattr(catalog, "_get_checked_redirects", fake_response)
    destination = tmp_path / "active.gguf"
    installed: list[ModelArtifact] = []

    async def installer(partial: Path, selected: ModelArtifact) -> None:
        os.replace(partial, destination)
        installed.append(selected)

    async def run() -> list[dict[str, Any]]:
        return [
            event
            async for event in catalog.download(
                artifact, destination, installer=installer
            )
        ]

    events = asyncio.run(run())
    assert events[-1]["type"] == "done"
    assert destination.read_bytes() == payload
    assert installed == [artifact]


def test_local_catalog_model_install_sets_active_model_metadata(tmp_path: Path) -> None:
    provider = LocalModelProvider(tmp_path / "active.gguf")
    partial = tmp_path / "active.gguf.partial"
    partial.write_bytes(b"GGUFtest")
    artifact = ModelArtifact(
        source="modelscope",
        repository_id="Qwen/Qwen3-GGUF",
        revision="main",
        filename="qwen3-Q4_K_M.gguf",
        model_name="Qwen3 Q4",
        size_bytes=8,
        sha256="f" * 64,
    )

    asyncio.run(provider.install_catalog_model(partial, artifact))
    assert provider.model_path.read_bytes() == b"GGUFtest"
    assert provider.available_models() == ["Qwen/Qwen3-GGUF/qwen3-Q4_K_M.gguf"]
    assert provider.metadata_path.is_file()


def test_local_model_search_api_returns_catalog_results_and_source_issues(
    client: TestClient, monkeypatch: pytest.MonkeyPatch
) -> None:
    from meshpilot.local.catalog import SourceIssue

    artifact = ModelArtifact(
        source="huggingface",
        repository_id="Qwen/Qwen3-GGUF",
        revision="abc123",
        filename="Qwen3-Q4_K_M.gguf",
        model_name="Qwen3 Q4",
        size_bytes=1024,
        sha256="a" * 64,
    )

    class FakeCatalog:
        async def search(
            self, query: str, limit: int
        ) -> tuple[list[ModelArtifact], list[SourceIssue]]:
            assert query == "Qwen3"
            assert limit == 10
            return [artifact], [SourceIssue("modelscope", "Hub request timed out")]

    monkeypatch.setattr(models_route, "model_catalog", FakeCatalog())
    response = client.post(
        "/api/local/models/search", json={"query": "Qwen3", "limit": 10}
    )
    assert response.status_code == 200
    assert response.json()["results"][0]["repository_id"] == "Qwen/Qwen3-GGUF"
    assert response.json()["source_issues"][0]["source"] == "modelscope"


def test_model_catalog_searches_huggingface_and_modelscope_with_mocked_hubs(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    original_client = httpx.AsyncClient

    def respond(request: httpx.Request) -> httpx.Response:
        if request.url.host == "huggingface.co" and request.url.path == "/api/models":
            return httpx.Response(
                200,
                json=[
                    {
                        "id": "Qwen/Qwen3-GGUF",
                        "sha": "0123456789abcdef",
                        "downloads": 100,
                        "likes": 20,
                        "cardData": {"license": "apache-2.0"},
                        "siblings": [
                            {
                                "rfilename": "Qwen3-Q4_K_M.gguf",
                                "size": 4096,
                                "lfs": {"oid": "a" * 64},
                            }
                        ],
                    }
                ],
                request=request,
            )
        if (
            request.url.host == "modelscope.cn"
            and request.url.path == "/openapi/v1/models"
        ):
            return httpx.Response(
                200,
                json={
                    "data": {
                        "models": [
                            {
                                "id": "Qwen/Qwen3-GGUF",
                                "downloads": 80,
                                "likes": 12,
                                "license": "Apache License 2.0",
                            }
                        ]
                    }
                },
                request=request,
            )
        if request.url.host == "modelscope.cn" and request.url.path.endswith(
            "/repo/files"
        ):
            return httpx.Response(
                200,
                json={
                    "Code": 200,
                    "Data": {
                        "Files": [
                            {
                                "Path": "Qwen3-Q4_K_M.gguf",
                                "Size": 4096,
                                "Sha256": "b" * 64,
                            }
                        ]
                    },
                },
                request=request,
            )
        return httpx.Response(404, request=request)

    def client_factory(*args: Any, **kwargs: Any) -> httpx.AsyncClient:
        kwargs["transport"] = httpx.MockTransport(respond)
        return original_client(*args, **kwargs)

    monkeypatch.setattr(model_catalog_module.httpx, "AsyncClient", client_factory)
    artifacts, issues = asyncio.run(ModelCatalog().search("Qwen3", limit=8))
    assert {artifact.source for artifact in artifacts} == {"huggingface", "modelscope"}
    assert not issues
    assert all(artifact.sha256 for artifact in artifacts)


def test_model_catalog_rejects_traversal_and_untrusted_repositories() -> None:
    with pytest.raises(ValueError, match="repository"):
        ModelCatalog._validate_identifiers("attacker/repo/extra", "main", "model.gguf")
    with pytest.raises(ValueError, match="filename"):
        ModelCatalog._validate_identifiers("Qwen/model", "main", "../../outside.gguf")
    with pytest.raises(ValueError, match="Only single-file GGUF"):
        ModelCatalog._validate_identifiers("Qwen/model", "main", "install.py")


def test_model_catalog_revalidates_hub_file_metadata_before_download(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    original_client = httpx.AsyncClient

    def respond(request: httpx.Request) -> httpx.Response:
        assert request.url.host == "huggingface.co"
        assert request.url.path.endswith("/tree/012345")
        return httpx.Response(
            200,
            json=[
                {
                    "path": "Qwen3-Q4_K_M.gguf",
                    "size": 4096,
                    "lfs": {"oid": "c" * 64},
                }
            ],
            request=request,
        )

    def client_factory(*args: Any, **kwargs: Any) -> httpx.AsyncClient:
        kwargs["transport"] = httpx.MockTransport(respond)
        return original_client(*args, **kwargs)

    monkeypatch.setattr(model_catalog_module.httpx, "AsyncClient", client_factory)
    artifact = asyncio.run(
        ModelCatalog().get_verified_artifact(
            "huggingface", "Qwen/Qwen3-GGUF", "012345", "Qwen3-Q4_K_M.gguf"
        )
    )
    assert artifact.size_bytes == 4096
    assert artifact.sha256 == "c" * 64


def test_local_model_catalog_download_api_verifies_selected_file_and_streams(
    client: TestClient, monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    artifact = ModelArtifact(
        source="huggingface",
        repository_id="Qwen/Qwen3-GGUF",
        revision="abc123",
        filename="Qwen3-Q4_K_M.gguf",
        model_name="Qwen3 Q4",
        size_bytes=4096,
        sha256="d" * 64,
    )

    class FakeCatalog:
        async def get_verified_artifact(
            self, source: str, repository_id: str, revision: str, filename: str
        ) -> ModelArtifact:
            assert (source, repository_id, revision, filename) == (
                "huggingface",
                "Qwen/Qwen3-GGUF",
                "abc123",
                "Qwen3-Q4_K_M.gguf",
            )
            return artifact

        async def download(
            self, selected: ModelArtifact, destination: Path, *, installer: Any
        ) -> AsyncGenerator[dict[str, Any], None]:
            assert selected == artifact
            assert destination == tmp_path / "active.gguf"
            yield {"type": "done", "path": str(destination), "downloaded_bytes": 4096}

    monkeypatch.setattr(models_route, "model_catalog", FakeCatalog())
    monkeypatch.setattr(
        models_route.local_model_provider, "model_path", tmp_path / "active.gguf"
    )
    response = client.post(
        "/api/local/models/download",
        json={
            "source": "huggingface",
            "repository_id": "Qwen/Qwen3-GGUF",
            "revision": "abc123",
            "filename": "Qwen3-Q4_K_M.gguf",
        },
    )
    assert response.status_code == 200
    assert '"type": "done"' in response.text
    assert "data: [DONE]" in response.text
    assert not models_route._model_download_lock.locked()
