"""User-defined OpenAI-compatible endpoint with optional keyring auth."""

from __future__ import annotations

from meshpilot.llm.providers.openai_compat import OpenAICompatibleProvider
from meshpilot.llm.runtime import get_provider_setting


class CustomProvider(OpenAICompatibleProvider):
    name = "custom"
    secret_name = "custom_api_key"
    default_model = ""

    @property
    def default_model(self) -> str:
        return get_provider_setting("custom_model") or getattr(self, "_default_model", "")

    @default_model.setter
    def default_model(self, value: str) -> None:
        self._default_model = value

    @property
    def base_url(self) -> str:
        return get_provider_setting("custom_base_url").rstrip("/")

    def is_configured(self) -> bool:
        return bool(self.base_url)

    async def is_available(self) -> bool:
        if not self.is_configured():
            return False
        if not self.available_models():
            await self.refresh_models()
        return bool(self.available_models())

    def available_models(self) -> list[str]:
        configured_model = get_provider_setting("custom_model")
        if configured_model:
            return [configured_model]
        return super().available_models()

    async def health_check(self) -> bool:
        return bool(await self.refresh_models())

    async def refresh_models(self) -> list[str]:
        models = await super().refresh_models()
        if not get_provider_setting("custom_model") and models:
            self.default_model = models[0]
        return self.available_models()
