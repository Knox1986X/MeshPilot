"""Lazy Qwen3-4B local provider and explicit GGUF download support."""

from __future__ import annotations

import asyncio
import gc
import json
import logging
import os
import shutil
import time
from collections.abc import AsyncGenerator
from pathlib import Path
from typing import TYPE_CHECKING, Any

import httpx

if TYPE_CHECKING:
    from meshpilot.local.catalog import ModelArtifact

from meshpilot.llm.base import LLMProvider, ProviderError

MODEL_FILENAME = "qwen3-4b-q4_k_m.gguf"
MODEL_REPOSITORY = "Qwen/Qwen3-4B-GGUF"
MODEL_HF_FILENAME = "Qwen3-4B-Q4_K_M.gguf"
MODEL_DIRECTORY = Path.home() / ".local" / "share" / "meshpilot" / "models"
LOGGER = logging.getLogger("meshpilot.local.model")


class LocalModelProvider(LLMProvider):
    """One local model, loaded on demand and released after ten idle minutes."""

    name = "local"
    secret_name = ""
    legacy_default_model = "qwen3-4b-q4_k_m"
    idle_timeout_seconds = 10 * 60
    idle_check_seconds = 60

    def __init__(self, model_path: Path | None = None) -> None:
        self.model_path = model_path or MODEL_DIRECTORY / MODEL_FILENAME
        self._model: Any | None = None
        self._gpu_layers_active = 0
        self._gpu_fallback_reason: str | None = None
        self._load_lock = asyncio.Lock()
        self._inference_lock = asyncio.Lock()
        self._last_used = 0.0
        self._idle_task: asyncio.Task[None] | None = None
        self._idle_stop: asyncio.Event | None = None

    @property
    def metadata_path(self) -> Path:
        return self.model_path.with_suffix(self.model_path.suffix + ".metadata.json")

    @property
    def default_model(self) -> str:
        try:
            metadata = json.loads(self.metadata_path.read_text(encoding="utf-8"))
            model_name = metadata.get("model_name")
            if isinstance(model_name, str) and model_name:
                return model_name
        except (OSError, ValueError, AttributeError):
            pass
        return self.legacy_default_model

    def is_configured(self) -> bool:
        return self.model_path.is_file()

    def available_models(self) -> list[str]:
        return [self.default_model]

    async def install_catalog_model(
        self, partial_path: Path, artifact: ModelArtifact
    ) -> None:
        """Atomically activate one verified model, unloading the prior local model."""
        async with self._inference_lock:
            model = self._model
            self._model = None
            self._gpu_layers_active = 0
            self._gpu_fallback_reason = None
            if model is not None:
                close_method = getattr(model, "close", None)
                if callable(close_method):
                    await asyncio.to_thread(close_method)
                del model
                await asyncio.to_thread(gc.collect)
            self.model_path.parent.mkdir(parents=True, exist_ok=True)
            await asyncio.to_thread(os.replace, partial_path, self.model_path)
            metadata = {
                "model_name": artifact.repository_id
                + "/"
                + Path(artifact.filename).name,
                "source": artifact.source,
                "repository_id": artifact.repository_id,
                "revision": artifact.revision,
                "filename": artifact.filename,
                "sha256": artifact.sha256,
            }
            metadata_partial = self.metadata_path.with_suffix(
                self.metadata_path.suffix + ".partial"
            )
            await asyncio.to_thread(
                metadata_partial.write_text,
                json.dumps(metadata, ensure_ascii=True),
                "utf-8",
            )
            await asyncio.to_thread(os.replace, metadata_partial, self.metadata_path)
            self._last_used = 0.0

    def runtime_status(self) -> dict[str, Any]:
        """Report whether the optional engine and its GPU backend are available."""
        try:
            import llama_cpp
        except ImportError:
            return {
                "engine_available": False,
                "gpu_offload_available": False,
                "active_gpu_layers": 0,
                "runtime": "llama.cpp is not installed",
            }
        supports_gpu = getattr(llama_cpp, "llama_supports_gpu_offload", None)
        gpu_available = False
        if callable(supports_gpu):
            try:
                gpu_available = bool(supports_gpu())
            except Exception:
                gpu_available = False
        if self._gpu_layers_active == -1:
            runtime = "GPU · all layers"
        elif self._gpu_layers_active > 0:
            runtime = f"GPU · {self._gpu_layers_active} layers"
        elif self._model is not None and self._gpu_fallback_reason:
            runtime = "CPU fallback · GPU model load failed"
        elif gpu_available:
            runtime = "CUDA backend ready · model loads on demand"
        else:
            runtime = "CPU · CUDA backend not detected"
        return {
            "engine_available": True,
            "gpu_offload_available": gpu_available,
            "active_gpu_layers": self._gpu_layers_active,
            "runtime": runtime,
        }

    async def health_check(self) -> bool:
        if not self.model_path.is_file():
            return False
        return bool(self.runtime_status()["engine_available"])

    def start_idle_monitor(self) -> None:
        if self._idle_task is not None and not self._idle_task.done():
            return
        self._idle_stop = asyncio.Event()
        self._idle_task = asyncio.create_task(self._idle_unload_loop())

    async def stop_idle_monitor(self) -> None:
        if self._idle_stop is not None:
            self._idle_stop.set()
        if self._idle_task is not None:
            await self._idle_task
        self._idle_task = None
        self._idle_stop = None

    async def _idle_unload_loop(self) -> None:
        stop_event = self._idle_stop
        if stop_event is None:
            return
        while True:
            try:
                await asyncio.wait_for(
                    stop_event.wait(), timeout=self.idle_check_seconds
                )
                return
            except TimeoutError:
                await self.unload_if_idle()

    def _load_model_sync(self) -> Any:
        try:
            import llama_cpp
        except ImportError as exc:
            raise ProviderError(
                self.name,
                "Local model support is missing; rerun the MeshPilot installer to install llama.cpp",
                retryable=False,
            ) from exc
        if not self.model_path.is_file():
            raise ProviderError(
                self.name,
                f"Local GGUF is missing at {self.model_path}; download Qwen3 from Settings",
                retryable=False,
            )

        supports_gpu = getattr(llama_cpp, "llama_supports_gpu_offload", None)
        try:
            gpu_layers = -1 if callable(supports_gpu) and supports_gpu() else 0
        except Exception:
            gpu_layers = 0
        options = {
            "model_path": str(self.model_path),
            "n_ctx": 4096,
            "n_threads": max(1, (os.cpu_count() or 4) - 1),
            "verbose": False,
        }
        if gpu_layers:
            try:
                model = llama_cpp.Llama(**options, n_gpu_layers=gpu_layers)
                self._gpu_layers_active = gpu_layers
                self._gpu_fallback_reason = None
                return model
            except Exception as exc:
                self._gpu_fallback_reason = exc.__class__.__name__
                LOGGER.warning(
                    "GPU model load failed (%s); retrying with CPU inference",
                    exc.__class__.__name__,
                )
        model = llama_cpp.Llama(**options, n_gpu_layers=0)
        self._gpu_layers_active = 0
        return model

    async def _get_model(self) -> Any:
        if self._model is not None:
            return self._model
        async with self._load_lock:
            if self._model is None:
                self._model = await asyncio.to_thread(self._load_model_sync)
        self._last_used = time.monotonic()
        return self._model

    async def unload_if_idle(self) -> bool:
        if self._model is None or not self._last_used:
            return False
        if time.monotonic() - self._last_used < self.idle_timeout_seconds:
            return False
        async with self._inference_lock:
            if (
                self._model is None
                or time.monotonic() - self._last_used < self.idle_timeout_seconds
            ):
                return False
            model = self._model
            self._model = None
            self._gpu_layers_active = 0
            self._gpu_fallback_reason = None
            close_method = getattr(model, "close", None)
            if callable(close_method):
                await asyncio.to_thread(close_method)
            del model
            await asyncio.to_thread(gc.collect)
            self._last_used = 0.0
        return True

    async def chat(
        self,
        messages: list[dict[str, str]],
        model: str,
        stream: bool,
        **kwargs: Any,
    ) -> AsyncGenerator[str, None]:
        async with self._inference_lock:
            local_model = await self._get_model()
            max_tokens = min(int(kwargs.get("max_tokens", 1024)), 4096)
            self._last_used = time.monotonic()
            if not stream:
                try:
                    response = await asyncio.to_thread(
                        local_model.create_chat_completion,
                        messages=messages,
                        max_tokens=max_tokens,
                        stream=False,
                    )
                    content = response["choices"][0]["message"].get("content", "")
                    if isinstance(content, str) and content:
                        yield content
                except Exception as exc:
                    raise ProviderError(
                        self.name,
                        f"Local model inference failed ({exc.__class__.__name__})",
                    ) from exc
                finally:
                    self._last_used = time.monotonic()
                return

            try:
                iterator = await asyncio.to_thread(
                    local_model.create_chat_completion,
                    messages=messages,
                    max_tokens=max_tokens,
                    stream=True,
                )
                sentinel = object()
                while True:
                    chunk = await asyncio.to_thread(next, iterator, sentinel)
                    if chunk is sentinel:
                        break
                    choices = chunk.get("choices", [])
                    if not choices:
                        continue
                    delta = choices[0].get("delta", {}).get("content", "")
                    if isinstance(delta, str) and delta:
                        yield delta
            except asyncio.CancelledError:
                raise
            except Exception as exc:
                raise ProviderError(
                    self.name,
                    f"Local model inference failed ({exc.__class__.__name__})",
                ) from exc
            finally:
                self._last_used = time.monotonic()

    async def download_model(self) -> AsyncGenerator[dict[str, Any], None]:
        """Download the pinned quantized GGUF and yield byte progress updates."""
        if self.model_path.is_file():
            yield {
                "type": "done",
                "path": str(self.model_path),
                "downloaded_bytes": self.model_path.stat().st_size,
            }
            return
        try:
            from huggingface_hub import hf_hub_url
        except ImportError:
            yield {
                "type": "error",
                "message": "Install MeshPilot with the [local] extra to download the local model.",
            }
            return

        self.model_path.parent.mkdir(parents=True, exist_ok=True)
        partial_path = self.model_path.with_suffix(self.model_path.suffix + ".partial")
        url = hf_hub_url(repo_id=MODEL_REPOSITORY, filename=MODEL_HF_FILENAME)
        downloaded = 0
        total: int | None = None
        last_report = 0.0
        try:
            async with (
                httpx.AsyncClient(timeout=None, follow_redirects=True) as client,
                client.stream("GET", url) as response,
            ):
                if not response.is_success:
                    await response.aread()
                    raise RuntimeError(
                        f"Hugging Face Hub returned HTTP {response.status_code}"
                    )
                header = response.headers.get("content-length")
                total = int(header) if header and header.isdigit() else None
                if (
                    total is not None
                    and shutil.disk_usage(self.model_path.parent).free
                    < total + 100 * 1024 * 1024
                ):
                    raise OSError("Not enough free disk space for the quantized model")
                with partial_path.open("wb") as output:
                    async for chunk in response.aiter_bytes(chunk_size=1024 * 1024):
                        if not chunk:
                            continue
                        await asyncio.to_thread(output.write, chunk)
                        downloaded += len(chunk)
                        now = time.monotonic()
                        if now - last_report >= 0.5:
                            percent = (
                                round(downloaded * 100 / total, 2) if total else None
                            )
                            yield {
                                "type": "progress",
                                "downloaded_bytes": downloaded,
                                "total_bytes": total,
                                "percent": percent,
                            }
                            last_report = now
            await asyncio.to_thread(os.replace, partial_path, self.model_path)
            yield {
                "type": "done",
                "path": str(self.model_path),
                "downloaded_bytes": downloaded,
                "total_bytes": total,
                "percent": 100,
            }
        except (OSError, RuntimeError, httpx.HTTPError) as exc:
            try:
                partial_path.unlink(missing_ok=True)
            except OSError:
                pass
            yield {"type": "error", "message": str(exc)}


local_model_provider = LocalModelProvider()
