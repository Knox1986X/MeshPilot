"""Groq provider using its OpenAI-compatible Chat Completions API."""

from __future__ import annotations

import json
import time
from collections import deque
from collections.abc import AsyncGenerator
from typing import Any

import httpx

from meshpilot.llm.base import LLMProvider, ProviderError
from meshpilot.security.secrets import get_secret


class GroqProvider(LLMProvider):
    name = "groq"
    secret_name = "groq_api_key"
    default_model = "llama-3.3-70b-versatile"
    base_url = "https://api.groq.com/openai/v1"
    requests_per_minute = 30

    def __init__(self, timeout: float = 90.0) -> None:
        self.timeout = timeout
        self._requests: deque[float] = deque()
        self._models: list[str] = [self.default_model]

    def available_models(self) -> list[str]:
        return list(self._models)

    @staticmethod
    def _parse_model_list(payload: dict[str, Any]) -> list[str]:
        """Keep active text/chat models from Groq's live model catalogue."""
        raw_models = payload.get("data", [])
        if not isinstance(raw_models, list):
            return []
        excluded = ("whisper", "embed", "speech", "transcription", "tts")
        models: list[str] = []
        for item in raw_models:
            if not isinstance(item, dict):
                continue
            model_id = item.get("id")
            if not isinstance(model_id, str) or not model_id:
                continue
            if item.get("active") is False or any(term in model_id.casefold() for term in excluded):
                continue
            models.append(model_id)
        return models

    async def refresh_models(self) -> list[str]:
        api_key = get_secret(self.secret_name)
        if not api_key:
            self._models = []
            return []
        try:
            async with httpx.AsyncClient(timeout=8.0) as client:
                response = await client.get(
                    f"{self.base_url}/models",
                    headers={"authorization": f"Bearer {api_key}"},
                )
            if not response.is_success:
                return []
            self._models = self._parse_model_list(response.json())
            if self._models and self.default_model not in self._models:
                self.default_model = self._models[0]
        except (httpx.HTTPError, ValueError):
            return self.available_models()
        return self.available_models()

    async def is_available(self) -> bool:
        return bool(await self.refresh_models())

    def _reserve_request(self) -> None:
        now = time.monotonic()
        while self._requests and now - self._requests[0] >= 60:
            self._requests.popleft()
        if len(self._requests) >= self.requests_per_minute:
            raise ProviderError(self.name, "Groq local requests-per-minute limit reached", retryable=False)
        self._requests.append(now)

    async def chat(
        self,
        messages: list[dict[str, str]],
        model: str,
        stream: bool,
        **kwargs: Any,
    ) -> AsyncGenerator[str, None]:
        api_key = get_secret(self.secret_name)
        if not api_key:
            raise ProviderError(self.name, "Groq API key is not configured", retryable=False)
        self._reserve_request()
        payload: dict[str, Any] = {
            "model": model,
            "messages": messages,
            "stream": stream,
            "max_tokens": int(kwargs.get("max_tokens", 1024)),
        }
        headers = {"authorization": f"Bearer {api_key}", "content-type": "application/json"}
        try:
            async with httpx.AsyncClient(timeout=self.timeout) as client:
                if stream:
                    async with client.stream("POST", f"{self.base_url}/chat/completions", headers=headers, json=payload) as response:
                        await self._check_response(response)
                        async for line in response.aiter_lines():
                            if not line.startswith("data:"):
                                continue
                            data = line[5:].strip()
                            if data == "[DONE]":
                                break
                            text = self._extract_delta(data)
                            if text:
                                yield text
                else:
                    response = await client.post(f"{self.base_url}/chat/completions", headers=headers, json=payload)
                    await self._check_response(response)
                    text = self._extract_delta(json.dumps(response.json()), full_response=True)
                    if text:
                        yield text
        except httpx.TimeoutException as exc:
            raise ProviderError(self.name, "Groq request timed out") from exc
        except httpx.HTTPError as exc:
            raise ProviderError(self.name, f"Groq connection failed: {exc.__class__.__name__}") from exc

    async def _check_response(self, response: httpx.Response) -> None:
        if response.is_success:
            return
        await response.aread()
        retryable = response.status_code in (429, 503) or response.status_code >= 500
        try:
            detail = str(response.json().get("error", {}).get("message", "request failed"))[:240]
        except (ValueError, AttributeError):
            detail = "request failed"
        raise ProviderError(self.name, f"Groq returned HTTP {response.status_code}: {detail}", retryable=retryable)

    @staticmethod
    def _extract_delta(payload: str, full_response: bool = False) -> str:
        try:
            data = json.loads(payload)
            choices = data.get("choices", [])
            if not choices:
                return ""
            choice = choices[0]
            if full_response:
                content = choice.get("message", {}).get("content", "")
            else:
                content = choice.get("delta", {}).get("content", "")
            return content if isinstance(content, str) else ""
        except (ValueError, TypeError, AttributeError):
            return ""

    async def health_check(self) -> bool:
        return bool(await self.refresh_models())
