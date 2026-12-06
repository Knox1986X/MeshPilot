"""Arena provider speaking to a local LMArenaBridge instance."""

from __future__ import annotations

from typing import Any

import httpx

from meshpilot.arena.bridge import bridge_manager
from meshpilot.llm.base import ProviderError
from meshpilot.llm.providers.openai_compat import OpenAICompatibleProvider
from meshpilot.llm.runtime import DEFAULT_ARENA_BASE_URL, get_provider_setting
from meshpilot.security.secrets import get_secret


class ArenaProvider(OpenAICompatibleProvider):
    name = "arena"
    secret_name = "arena_api_key"
    default_model = ""
    degraded_cooldown_seconds = 300

    @property
    def base_url(self) -> str:
        return get_provider_setting("arena_base_url").rstrip("/")

    def is_configured(self) -> bool:
        configured_url = get_provider_setting("arena_base_url").rstrip("/")
        return bridge_manager.is_running() or bool(configured_url and configured_url != DEFAULT_ARENA_BASE_URL)

    def headers(self) -> dict[str, str]:
        headers = {"content-type": "application/json"}
        api_key = get_secret(self.secret_name)
        if api_key:
            headers["authorization"] = f"Bearer {api_key}"
        return headers

    async def start_bridge(self) -> bool:
        if self.base_url == DEFAULT_ARENA_BASE_URL:
            return await bridge_manager.start()
        return await self.health_check()

    async def is_available(self) -> bool:
        if not await self.health_check():
            return False
        if not self.available_models():
            await self.refresh_models()
        return bool(self.available_models())

    async def health_check(self) -> bool:
        if not self.base_url:
            return False
        try:
            async with httpx.AsyncClient(timeout=8.0) as client:
                response = await client.get(f"{self.base_url}/health", headers=self.headers())
            return response.is_success
        except httpx.HTTPError:
            return False

    async def refresh_models(self) -> list[str]:
        return await super().refresh_models()

    async def _check_response(self, response: httpx.Response) -> None:
        if response.is_success:
            return
        await response.aread()
        try:
            payload: dict[str, Any] = response.json()
            detail = str(payload.get("error", {}).get("message", payload.get("message", "request failed")))
        except (ValueError, AttributeError):
            detail = response.text
        folded = detail.casefold()
        daily_credit_exhausted = "daily" in folded and "credit" in folded
        if daily_credit_exhausted or any(term in folded for term in ("credits exhausted", "credit exhausted", "come back tomorrow")):
            self.degraded_cooldown_seconds = 60 * 60
            raise ProviderError(
                self.name,
                "Arena daily credits are exhausted",
                retryable=False,
                cooldown_seconds=60 * 60,
            )
        self.degraded_cooldown_seconds = 300
        retryable = response.status_code in (429, 503) or response.status_code >= 500
        raise ProviderError(
            self.name,
            f"Arena bridge returned HTTP {response.status_code}: {detail[:200]}",
            retryable=retryable,
        )
