"""Provider priority, retries, health tracking, and graceful failover."""

from __future__ import annotations

import asyncio
import time
from collections.abc import AsyncGenerator, Sequence
from contextlib import suppress
from typing import Any

import httpx
import tiktoken

from meshpilot.db.database import Database, database
from meshpilot.llm.base import LLMProvider, ProviderError
from meshpilot.llm.providers.arena import ArenaProvider
from meshpilot.llm.providers.custom import CustomProvider
from meshpilot.llm.providers.google import GoogleProvider
from meshpilot.llm.providers.groq import GroqProvider
from meshpilot.llm.providers.ollama import OllamaProvider
from meshpilot.llm.providers.openrouter import OpenRouterProvider
from meshpilot.local.model import LocalModelProvider


class AllProvidersFailed(RuntimeError):
    """Raised when no configured provider can complete a request."""


class LLMRouter:
    """Try configured providers in priority order and record provider health."""

    degraded_seconds = 5 * 60

    def __init__(self, db: Database = database, providers: Sequence[LLMProvider] | None = None) -> None:
        self.db = db
        self.providers = list(providers) if providers is not None else [
            ArenaProvider(),
            GoogleProvider(),
            GroqProvider(),
            OpenRouterProvider(),
            OllamaProvider(),
            CustomProvider(),
            LocalModelProvider(),
        ]
        try:
            self._encoding = tiktoken.get_encoding("cl100k_base")
        except Exception:
            self._encoding = None

    @staticmethod
    def _configured(provider: LLMProvider) -> bool:
        try:
            return provider.is_configured()
        except Exception:
            return False

    def available_models(self) -> list[dict[str, Any]]:
        return [
            {"provider": provider.name, "models": provider.available_models(), "configured": self._configured(provider)}
            for provider in self.providers
        ]

    async def model_catalog(self) -> list[dict[str, Any]]:
        async def refresh(provider: LLMProvider) -> None:
            if self._configured(provider):
                try:
                    await provider.refresh_models()
                except Exception:
                    return

        await asyncio.gather(*(refresh(provider) for provider in self.providers))
        return self.available_models()

    async def retry_provider(self, name: str) -> dict[str, Any]:
        provider = next((item for item in self.providers if item.name == name), None)
        if provider is None:
            raise KeyError(name)
        start_bridge = getattr(provider, "start_bridge", None)
        if start_bridge is not None:
            try:
                await start_bridge()
            except Exception:
                pass
        if not self._configured(provider):
            status, error = "down", "Provider is not configured or reachable"
        else:
            try:
                healthy = await provider.health_check()
            except Exception:
                healthy = False
            status = "ok" if healthy else "degraded"
            error = None if healthy else "Provider health check failed"
        await self._set_health(name, status, error)
        return {"provider": name, "status": status, "configured": self._configured(provider), "last_error": error}

    async def health(self) -> list[dict[str, Any]]:
        async def check_provider(provider: LLMProvider) -> None:
            if not self._configured(provider):
                await self._set_health(provider.name, "down", "Provider is not configured or reachable")
                return
            if await self._recently_degraded(provider.name):
                return
            try:
                healthy = await provider.health_check()
            except Exception:
                healthy = False
            if healthy:
                await self._set_health(provider.name, "ok")
            else:
                await self._set_health(provider.name, "degraded", "Provider health check failed")

        await asyncio.gather(*(check_provider(provider) for provider in self.providers))
        async with self.db.connect() as connection:
            cursor = await connection.execute(
                "SELECT provider, status, last_error, degraded_at, updated_at FROM provider_health"
            )
            rows = {row["provider"]: dict(row) for row in await cursor.fetchall()}
        return [
            {
                "provider": provider.name,
                "status": rows.get(provider.name, {}).get("status", "unknown"),
                "configured": self._configured(provider),
                "last_error": rows.get(provider.name, {}).get("last_error"),
                "degraded_at": rows.get(provider.name, {}).get("degraded_at"),
                "updated_at": rows.get(provider.name, {}).get("updated_at"),
            }
            for provider in self.providers
        ]

    async def _recently_degraded(self, provider: str) -> bool:
        async with self.db.connect() as connection:
            cursor = await connection.execute(
                "SELECT status, degraded_at, last_error FROM provider_health WHERE provider = ?", (provider,)
            )
            row = await cursor.fetchone()
        if row is None or row["status"] != "degraded" or not row["degraded_at"]:
            return False
        provider_object = next((item for item in self.providers if item.name == provider), None)
        cooldown = getattr(provider_object, "degraded_cooldown_seconds", self.degraded_seconds)
        last_error = str(row["last_error"] or "").casefold()
        if provider == "arena" and "credit" in last_error:
            cooldown = max(cooldown, 60 * 60)
        async with self.db.connect() as connection:
            cursor = await connection.execute(
                "SELECT (julianday('now') - julianday(?)) * 86400 < ? AS recent",
                (row["degraded_at"], cooldown),
            )
            result = await cursor.fetchone()
        recent = bool(result["recent"])
        if not recent:
            if provider_object is not None:
                provider_object.degraded_cooldown_seconds = self.degraded_seconds
            await self._set_health(provider, "ok")
        return recent

    async def _set_health(self, provider: str, status: str, error: str | None = None) -> None:
        async with self.db.connect() as connection:
            await connection.execute(
                """INSERT INTO provider_health (provider, status, last_error, degraded_at, updated_at)
                   VALUES (?, ?, ?, CASE WHEN ? = 'degraded' THEN datetime('now') ELSE NULL END, datetime('now'))
                   ON CONFLICT(provider) DO UPDATE SET
                     status = excluded.status,
                     last_error = excluded.last_error,
                     degraded_at = CASE WHEN excluded.status = 'degraded'
                                        THEN COALESCE(provider_health.degraded_at, datetime('now'))
                                        ELSE NULL END,
                     updated_at = datetime('now')""",
                (provider, status, error, status),
            )

    def _token_count(self, text: str) -> int:
        if self._encoding is None:
            return max(1, len(text) // 4) if text else 0
        return len(self._encoding.encode(text))

    def _provider_order(self, requested_model: str | None) -> tuple[list[LLMProvider], str | None, str | None]:
        preferred: str | None = None
        model_id: str | None = None
        if requested_model and ":" in requested_model:
            provider_name, candidate_model = requested_model.split(":", 1)
            if provider_name in {provider.name for provider in self.providers}:
                preferred, model_id = provider_name, candidate_model
        elif requested_model:
            matched = next(
                (provider for provider in self.providers if requested_model in provider.available_models()),
                None,
            )
            if matched is not None:
                preferred, model_id = matched.name, requested_model
        ordered = list(self.providers)
        if preferred:
            # An explicit model choice starts at its provider; fallback still
            # traverses the remaining configured providers in priority order.
            ordered.sort(key=lambda provider: 0 if provider.name == preferred else 1)
        return ordered, preferred, model_id

    async def events(
        self,
        messages: list[dict[str, str]],
        *,
        model: str | None = None,
        stream: bool = True,
        max_tokens: int = 1024,
        cancel_event: asyncio.Event | None = None,
    ) -> AsyncGenerator[dict[str, Any], None]:
        """Generate token/error/done events while attempting provider failover."""
        ordered, preferred, requested_model = self._provider_order(model)
        attempted_any = False
        failure_details: list[str] = []
        for provider_index, provider in enumerate(ordered):
            if not self._configured(provider):
                failure_details.append(f"{provider.name}: API key is not configured")
                await self._set_health(provider.name, "down", "API key is not configured")
                if provider_index < len(ordered) - 1:
                    yield {"type": "error", "message": f"{provider.name} is not configured; switching to the next provider."}
                continue
            if await self._recently_degraded(provider.name):
                failure_details.append(f"{provider.name}: provider is in degraded cooldown")
                if provider_index < len(ordered) - 1:
                    yield {"type": "error", "message": f"{provider.name} is temporarily degraded; switching to the next provider."}
                continue
            try:
                available = await provider.is_available()
            except Exception:
                available = False
            if not available:
                failure_details.append(f"{provider.name}: provider is not reachable or has no usable models")
                await self._set_health(provider.name, "down", "Provider is not reachable or has no usable models")
                if provider_index < len(ordered) - 1:
                    yield {"type": "error", "message": f"{provider.name} is not reachable; switching to the next provider."}
                continue

            attempted_any = True
            selected_model = requested_model if provider.name == preferred and requested_model else provider.default_model
            if selected_model not in provider.available_models():
                selected_model = provider.default_model
            for attempt in range(3):
                started = time.perf_counter()
                chunks: list[str] = []
                try:
                    iterator = provider.chat(messages, selected_model, stream, max_tokens=max_tokens).__aiter__()
                    cancelled = False
                    while True:
                        if cancel_event is None:
                            try:
                                token = await anext(iterator)
                            except StopAsyncIteration:
                                break
                        else:
                            token_task = asyncio.create_task(anext(iterator))
                            stop_task = asyncio.create_task(cancel_event.wait())
                            completed, _ = await asyncio.wait(
                                {token_task, stop_task}, return_when=asyncio.FIRST_COMPLETED
                            )
                            if stop_task in completed and cancel_event.is_set():
                                token_task.cancel()
                                with suppress(asyncio.CancelledError, StopAsyncIteration):
                                    await token_task
                                with suppress(Exception):
                                    await iterator.aclose()
                                cancelled = True
                                break
                            stop_task.cancel()
                            with suppress(asyncio.CancelledError):
                                await stop_task
                            try:
                                token = token_task.result()
                            except StopAsyncIteration:
                                break
                        if token:
                            chunks.append(token)
                            yield {"type": "token", "content": token}
                    content = "".join(chunks)
                    if cancelled:
                        input_text = "\n".join(message.get("content", "") for message in messages)
                        yield {
                            "type": "done",
                            "cancelled": True,
                            "usage": {
                                "tokens_in": self._token_count(input_text),
                                "tokens_out": self._token_count(content),
                                "latency_ms": round((time.perf_counter() - started) * 1000),
                                "provider": provider.name,
                                "model": selected_model,
                            },
                        }
                        return
                    provider.degraded_cooldown_seconds = self.degraded_seconds
                    await self._set_health(provider.name, "ok")
                    input_text = "\n".join(message.get("content", "") for message in messages)
                    yield {
                        "type": "done",
                        "usage": {
                            "tokens_in": self._token_count(input_text),
                            "tokens_out": self._token_count(content),
                            "latency_ms": round((time.perf_counter() - started) * 1000),
                            "provider": provider.name,
                            "model": selected_model,
                        },
                    }
                    return
                except asyncio.CancelledError:
                    raise
                except Exception as exc:
                    retryable = isinstance(exc, (ProviderError, httpx.TimeoutException, httpx.ConnectError))
                    if isinstance(exc, ProviderError):
                        retryable = exc.retryable
                        if exc.cooldown_seconds is not None:
                            provider.degraded_cooldown_seconds = exc.cooldown_seconds
                    reason = str(exc) if isinstance(exc, ProviderError) else f"{provider.name} request failed ({exc.__class__.__name__})"
                    failure_details.append(f"{provider.name}: {reason[:240]}")
                    if chunks:
                        yield {"type": "error", "message": f"Discarding incomplete response from {provider.name} before retry/failover.", "reset": True}
                    if retryable and attempt < 2:
                        await asyncio.sleep(0.25 * (2 ** attempt))
                        continue
                    await self._set_health(provider.name, "degraded", reason[:500])
                    yield {"type": "error", "message": f"Provider {provider.name} failed: {reason}. Trying the next provider."}
                    break

        details = "; ".join(dict.fromkeys(failure_details))
        if not attempted_any:
            message = "No configured LLM provider is currently available. Check API keys and provider health."
        else:
            message = "All configured LLM providers failed."
        if details:
            message = f"{message} Details: {details}"
        yield {"type": "error", "message": message, "final": True}

    async def complete(
        self,
        messages: list[dict[str, str]],
        *,
        model: str | None = None,
        max_tokens: int = 1024,
    ) -> dict[str, Any]:
        content: list[str] = []
        usage: dict[str, Any] | None = None
        errors: list[str] = []
        async for event in self.events(messages, model=model, stream=False, max_tokens=max_tokens):
            if event["type"] == "token":
                content.append(event["content"])
            elif event["type"] == "error":
                errors.append(event["message"])
                if event.get("reset"):
                    content.clear()
            elif event["type"] == "done":
                usage = event["usage"]
        if usage is None:
            raise AllProvidersFailed(errors[-1] if errors else "No provider returned a response")
        return {"content": "".join(content), **usage}


llm_router = LLMRouter()
