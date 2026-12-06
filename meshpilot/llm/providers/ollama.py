"""Optional external Ollama server using its OpenAI-compatible endpoint."""

from __future__ import annotations

from typing import Any

import httpx

from meshpilot.llm.providers.openai_compat import OpenAICompatibleProvider
from meshpilot.llm.runtime import get_provider_setting


class OllamaProvider(OpenAICompatibleProvider):
    name = "ollama"
    secret_name = ""
    default_model = ""

    @property
    def base_url(self) -> str:
        return get_provider_setting("ollama_base_url").rstrip("/")

    @property
    def tags_url(self) -> str:
        base = self.base_url
        return base[:-3] if base.endswith("/v1") else base

    def is_configured(self) -> bool:
        return bool(self.base_url)

    def _parse_model_list(self, payload: dict[str, Any]) -> list[str]:
        models = payload.get("models", [])
        if not isinstance(models, list):
            return []
        return [
            str(item.get("name"))
            for item in models
            if isinstance(item, dict) and item.get("name")
        ]

    async def refresh_models(self) -> list[str]:
        if not self.base_url:
            self._models = []
            return []
        try:
            async with httpx.AsyncClient(timeout=5.0) as client:
                response = await client.get(f"{self.tags_url}/api/tags")
            if not response.is_success:
                self._models = []
                return []
            self._models = self._parse_model_list(response.json())
            if self._models:
                self.default_model = self._models[0]
        except (httpx.HTTPError, ValueError):
            self._models = []
        return self.available_models()

    async def is_available(self) -> bool:
        return bool(await self.refresh_models())

    async def health_check(self) -> bool:
        return bool(await self.refresh_models())
