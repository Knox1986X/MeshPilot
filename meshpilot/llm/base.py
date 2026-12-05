"""Provider contract and common request/response helpers."""

from __future__ import annotations

from abc import ABC, abstractmethod
from collections.abc import AsyncGenerator
from typing import Any


class ProviderError(RuntimeError):
    """A provider failure safe to report without leaking credentials."""

    def __init__(self, provider: str, message: str, *, retryable: bool = True) -> None:
        super().__init__(message)
        self.provider = provider
        self.retryable = retryable


class LLMProvider(ABC):
    """Abstract interface implemented by each chat completion backend."""

    name: str
    secret_name: str
    default_model: str

    def is_configured(self) -> bool:
        """Return whether required credentials are present."""
        from meshpilot.security.secrets import get_secret

        return bool(get_secret(self.secret_name))

    @abstractmethod
    async def chat(
        self,
        messages: list[dict[str, str]],
        model: str,
        stream: bool,
        **kwargs: Any,
    ) -> AsyncGenerator[str, None]:
        """Yield response text, in chunks for streaming requests."""
        raise NotImplementedError

    @abstractmethod
    async def health_check(self) -> bool:
        """Return whether the provider's API currently responds successfully."""
        raise NotImplementedError

    @abstractmethod
    def available_models(self) -> list[str]:
        """Return model identifiers supported by this provider."""
        raise NotImplementedError
