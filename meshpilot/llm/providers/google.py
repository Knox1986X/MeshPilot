"""Google AI Studio (Gemini) provider using the Generative Language API."""

from __future__ import annotations

import json
import time
from collections import deque
from collections.abc import AsyncGenerator
from typing import Any
from urllib.parse import quote

import httpx

from meshpilot.llm.base import LLMProvider, ProviderError
from meshpilot.security.secrets import get_secret


class GoogleProvider(LLMProvider):
    name = "google"
    secret_name = "google_api_key"
    default_model = "gemini-2.5-flash"
    base_url = "https://generativelanguage.googleapis.com/v1beta"
    token_limit_per_minute = 250_000

    def __init__(self, timeout: float = 90.0) -> None:
        self.timeout = timeout
        self._usage: deque[tuple[float, int]] = deque()

    def available_models(self) -> list[str]:
        return [self.default_model]

    def _reserve_tokens(self, messages: list[dict[str, str]], max_tokens: int) -> None:
        now = time.monotonic()
        while self._usage and now - self._usage[0][0] >= 60:
            self._usage.popleft()
        estimated = max(1, sum(len(message.get("content", "")) for message in messages) // 4)
        used = sum(tokens for _, tokens in self._usage)
        if used + estimated + max_tokens > self.token_limit_per_minute:
            raise ProviderError(self.name, "Google local token-per-minute limit reached", retryable=False)
        self._usage.append((now, estimated + max_tokens))

    @staticmethod
    def _convert_messages(messages: list[dict[str, str]]) -> tuple[dict[str, Any] | None, list[dict[str, Any]]]:
        system_parts: list[dict[str, str]] = []
        contents: list[dict[str, Any]] = []
        for message in messages:
            role = message.get("role", "user")
            text = message.get("content", "")
            if role == "system":
                system_parts.append({"text": text})
                continue
            contents.append({
                "role": "model" if role == "assistant" else "user",
                "parts": [{"text": text}],
            })
        system_instruction = {"parts": system_parts} if system_parts else None
        return system_instruction, contents

    async def chat(
        self,
        messages: list[dict[str, str]],
        model: str,
        stream: bool,
        **kwargs: Any,
    ) -> AsyncGenerator[str, None]:
        api_key = get_secret(self.secret_name)
        if not api_key:
            raise ProviderError(self.name, "Google AI Studio API key is not configured", retryable=False)
        max_tokens = int(kwargs.get("max_tokens", 1024))
        self._reserve_tokens(messages, max_tokens)
        system_instruction, contents = self._convert_messages(messages)
        payload: dict[str, Any] = {
            "contents": contents,
            "generationConfig": {"maxOutputTokens": max_tokens},
        }
        if system_instruction:
            payload["systemInstruction"] = system_instruction
        route = "streamGenerateContent?alt=sse" if stream else "generateContent"
        url = f"{self.base_url}/models/{quote(model, safe='')}:" + route
        headers = {"x-goog-api-key": api_key, "content-type": "application/json"}

        try:
            async with httpx.AsyncClient(timeout=self.timeout) as client:
                if stream:
                    async with client.stream("POST", url, headers=headers, json=payload) as response:
                        await self._check_response(response)
                        async for line in response.aiter_lines():
                            if not line.startswith("data:"):
                                continue
                            text = self._extract_text(line[5:].strip())
                            if text:
                                yield text
                else:
                    response = await client.post(url, headers=headers, json=payload)
                    await self._check_response(response)
                    text = self._extract_text(json.dumps(response.json()))
                    if text:
                        yield text
        except httpx.TimeoutException as exc:
            raise ProviderError(self.name, "Google AI Studio request timed out") from exc
        except httpx.HTTPError as exc:
            raise ProviderError(self.name, f"Google AI Studio connection failed: {exc.__class__.__name__}") from exc

    async def _check_response(self, response: httpx.Response) -> None:
        if response.is_success:
            return
        await response.aread()
        if response.status_code in (429, 503):
            retryable = True
        else:
            retryable = response.status_code >= 500
        detail = self._error_detail(response)
        raise ProviderError(self.name, f"Google AI Studio returned HTTP {response.status_code}: {detail}", retryable=retryable)

    @staticmethod
    def _error_detail(response: httpx.Response) -> str:
        try:
            body = response.json()
            return str(body.get("error", {}).get("message", "request failed"))[:240]
        except (ValueError, AttributeError):
            return "request failed"

    @staticmethod
    def _extract_text(payload: str) -> str:
        try:
            data = json.loads(payload)
            candidates = data.get("candidates", [])
            if not candidates:
                return ""
            parts = candidates[0].get("content", {}).get("parts", [])
            return "".join(
                part["text"] for part in parts if isinstance(part.get("text"), str)
            )
        except (ValueError, TypeError, AttributeError):
            return ""

    async def health_check(self) -> bool:
        api_key = get_secret(self.secret_name)
        if not api_key:
            return False
        try:
            async with httpx.AsyncClient(timeout=8.0) as client:
                response = await client.get(
                    f"{self.base_url}/models",
                    headers={"x-goog-api-key": api_key},
                )
            return response.is_success
        except httpx.HTTPError:
            return False
