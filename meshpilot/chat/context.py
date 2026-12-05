"""Token-aware context window selection for provider requests."""

from __future__ import annotations

from typing import Any

import tiktoken


class ContextManager:
    """Keep system instructions, the newest user message, and recent history."""

    def __init__(self, max_context_tokens: int = 8000) -> None:
        if max_context_tokens < 1:
            raise ValueError("max_context_tokens must be positive")
        self.max_context_tokens = max_context_tokens
        try:
            self._encoding = tiktoken.get_encoding("cl100k_base")
        except Exception:
            self._encoding = None

    def count_tokens(self, text: str) -> int:
        if self._encoding is not None:
            return len(self._encoding.encode(text))
        return max(1, len(text) // 4) if text else 0

    def _message_tokens(self, message: dict[str, Any]) -> int:
        return 4 + self.count_tokens(str(message.get("content", "")))

    def fit(
        self,
        messages: list[dict[str, Any]],
        *,
        max_context_tokens: int | None = None,
    ) -> list[dict[str, Any]]:
        """Return a chronological subset while always retaining system/user anchors."""
        if not messages:
            return []
        limit = self.max_context_tokens if max_context_tokens is None else max_context_tokens
        if limit < 1:
            raise ValueError("max_context_tokens must be positive")

        system_indexes = [index for index, message in enumerate(messages) if message.get("role") == "system"]
        latest_user_index = next(
            (index for index in range(len(messages) - 1, -1, -1) if messages[index].get("role") == "user"),
            None,
        )
        mandatory_indexes = set(system_indexes)
        if latest_user_index is not None:
            mandatory_indexes.add(latest_user_index)
        selected_indexes = set(mandatory_indexes)
        used_tokens = sum(self._message_tokens(messages[index]) for index in mandatory_indexes)

        for index in range(len(messages) - 1, -1, -1):
            if index in selected_indexes:
                continue
            size = self._message_tokens(messages[index])
            if used_tokens + size <= limit:
                selected_indexes.add(index)
                used_tokens += size

        return [messages[index] for index in sorted(selected_indexes)]

    def trim(self, messages: list[dict[str, Any]]) -> list[dict[str, Any]]:
        """Compatibility alias for the context-window operation."""
        return self.fit(messages)


context_manager = ContextManager()
