"""Shared OpenAI-compatible chat transport for optional Phase 4 providers."""

from __future__ import annotations

import json
from collections.abc import AsyncGenerator
from typing import Any

import httpx

from meshpilot.llm.base import LLMProvider, ProviderError
from meshpilot.security.secrets import get_secret


class OpenAICompatibleProvider(LLMProvider):
    """Common chat-completions client; no tool definitions are ever sent."""

    name = "openai-compatible"
    secret_name = ""
    default_model = ""
    timeout = 90.0

    def __init__(self) -> None:
        self._models: list[str] = []

    @property
    def base_url(self) -> str:
        raise NotImplementedError

    @property
    def chat_path(self) -> str:
        return "/chat/completions"

    @property
    def models_path(self) -> str:
        return "/models"

    def _api_key(self) -> str | None:
        return get_secret(self.secret_name) if self.secret_name else None

    def headers(self) -> dict[str, str]:
        headers = {"content-type": "application/json"}
        key = self._api_key()
        if key:
            headers["authorization"] = f"Bearer {key}"
        return headers

    def available_models(self) -> list[str]:
        return list(self._models)

    def _parse_model_list(self, payload: dict[str, Any]) -> list[str]:
        raw = payload.get("data", payload.get("models", []))
        if not isinstance(raw, list):
            return []
        models = [
            str(item.get("id") or item.get("name"))
            for item in raw
            if isinstance(item, dict) and (item.get("id") or item.get("name"))
        ]
        return models

    async def refresh_models(self) -> list[str]:
        if not self.base_url:
            self._models = []
            return []
        try:
            async with httpx.AsyncClient(timeout=8.0) as client:
                response = await client.get(f"{self.base_url}{self.models_path}", headers=self.headers())
            if not response.is_success:
                return self.available_models()
            self._models = self._parse_model_list(response.json())
            if self._models:
                self.default_model = self._models[0]
        except (httpx.HTTPError, ValueError):
            return self.available_models()
        return self.available_models()

    async def chat(
        self,
        messages: list[dict[str, str]],
        model: str,
        stream: bool,
        **kwargs: Any,
    ) -> AsyncGenerator[str, None]:
        if not self.base_url:
            raise ProviderError(self.name, f"{self.name} base URL is not configured", retryable=False)
        payload: dict[str, Any] = {
            "model": model,
            "messages": messages,
            "stream": stream,
            "max_tokens": int(kwargs.get("max_tokens", 1024)),
        }
        url = f"{self.base_url}{self.chat_path}"
        try:
            async with httpx.AsyncClient(timeout=self.timeout) as client:
                if stream:
                    async with client.stream("POST", url, headers=self.headers(), json=payload) as response:
                        await self._check_response(response)
                        async for line in response.aiter_lines():
                            if not line.startswith("data:"):
                                continue
                            data = line[5:].strip()
                            if data == "[DONE]":
                                break
                            text = self._extract_content(data, stream=True)
                            if text:
                                yield text
                else:
                    response = await client.post(url, headers=self.headers(), json=payload)
                    await self._check_response(response)
                    text = self._extract_content(json.dumps(response.json()), stream=False)
                    if text:
                        yield text
        except httpx.TimeoutException as exc:
            raise ProviderError(self.name, f"{self.name} request timed out") from exc
        except httpx.HTTPError as exc:
            raise ProviderError(self.name, f"{self.name} connection failed ({exc.__class__.__name__})") from exc

    async def _check_response(self, response: httpx.Response) -> None:
        if response.is_success:
            return
        await response.aread()
        try:
            payload = response.json()
            detail = str(payload.get("error", {}).get("message", "request failed"))
        except (ValueError, AttributeError):
            detail = "request failed"
        detail = detail[:240]
        retryable = response.status_code in (429, 503) or response.status_code >= 500
        raise ProviderError(
            self.name,
            f"{self.name} returned HTTP {response.status_code}: {detail}",
            retryable=retryable,
        )

    @staticmethod
    def _extract_content(payload: str, *, stream: bool) -> str:
        try:
            body = json.loads(payload)
            choices = body.get("choices", [])
            if not choices:
                return ""
            choice = choices[0]
            if stream:
                content = choice.get("delta", {}).get("content", "")
            else:
                content = choice.get("message", {}).get("content", "")
            return content if isinstance(content, str) else ""
        except (ValueError, TypeError, AttributeError):
            return ""

    async def health_check(self) -> bool:
        if not self.base_url:
            return False
        try:
            async with httpx.AsyncClient(timeout=8.0) as client:
                response = await client.get(f"{self.base_url}{self.models_path}", headers=self.headers())
            if response.is_success:
                self._models = self._parse_model_list(response.json())
                if self._models:
                    self.default_model = self._models[0]
                return True
            return False
        except (httpx.HTTPError, ValueError):
            return False
