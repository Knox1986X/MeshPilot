"""OpenRouter provider restricted to explicitly free models."""

from __future__ import annotations

from typing import Any

import httpx

from meshpilot.llm.providers.openai_compat import OpenAICompatibleProvider


class OpenRouterProvider(OpenAICompatibleProvider):
    name = "openrouter"
    secret_name = "openrouter_api_key"
    default_model = ""

    @property
    def base_url(self) -> str:
        return "https://openrouter.ai/api/v1"

    def _parse_model_list(self, payload: dict[str, Any]) -> list[str]:
        models = super()._parse_model_list(payload)
        return [model_id for model_id in models if model_id.endswith(":free")]

    async def is_available(self) -> bool:
        if not self.is_configured():
            return False
        if not self.available_models():
            await self.refresh_models()
        return bool(self.available_models())

    async def health_check(self) -> bool:
        return bool(await self.refresh_models())

    def headers(self) -> dict[str, str]:
        headers = super().headers()
        headers["http-referer"] = "http://localhost:8420"
        headers["x-title"] = "MeshPilot"
        return headers
