"""Explicitly managed local facts and relevance-based cross-chat retrieval."""

from __future__ import annotations

import re
import sqlite3
import uuid
from typing import Any

from meshpilot.db.database import Database, database


class MemoryFactNotFound(LookupError):
    """Raised when a requested memory fact does not exist."""


class MemoryValidationError(ValueError):
    """Raised for unsafe, duplicate, or invalid memory facts."""


class MemoryService:
    """Persist user-authored facts in SQLite and retrieve relevant excerpts."""

    max_facts = 100
    max_context_facts = 5
    max_context_chars = 3500
    _token_pattern = re.compile(r"[\w'-]+", re.UNICODE)
    _stop_words = frozenset({
        "about", "after", "again", "also", "and", "are", "can", "could", "did", "does",
        "for", "from", "how", "into", "its", "just", "make", "more", "most", "not", "our",
        "please", "should", "some", "than", "that", "the", "their", "them", "then", "there",
        "these", "this", "those", "through", "use", "using", "was", "what", "when", "where",
        "which", "who", "why", "will", "with", "would", "you", "your",
    })
    _sensitive_key = re.compile(r"\b(?:password|passwd|secret|api[ _-]?key|access[ _-]?token|private[ _-]?key|credential)\b", re.IGNORECASE)
    _sensitive_value = re.compile(
        r"(?:\b(?:password|passphrase|api[ _-]?key|access[ _-]?token|secret[ _-]?key)\s*[:=]\s*\S+"
        r"|\bBearer\s+[A-Za-z0-9._~-]{16,}|sk-[A-Za-z0-9_-]{16,}|gh[pousr]_[A-Za-z0-9]{20,}"
        r"|AKIA[0-9A-Z]{16}|-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----)",
        re.IGNORECASE,
    )

    def __init__(self, db: Database = database) -> None:
        self.db = db

    @classmethod
    def _normalize(cls, key: str, value: str) -> tuple[str, str]:
        clean_key = " ".join(key.split()).strip()
        clean_value = value.strip()
        if not clean_key or len(clean_key) > 80:
            raise MemoryValidationError("Memory name must be between 1 and 80 characters")
        if not clean_value or len(clean_value) > 1000:
            raise MemoryValidationError("Memory value must be between 1 and 1000 characters")
        if cls._sensitive_key.search(clean_key) or cls._sensitive_value.search(clean_value):
            raise MemoryValidationError("Credentials and secret keys must not be stored in memory")
        return clean_key, clean_value

    async def list_facts(self) -> list[dict[str, Any]]:
        async with self.db.connect() as connection:
            cursor = await connection.execute(
                "SELECT id, key, value, source, created_at, updated_at "
                "FROM memory_facts ORDER BY updated_at DESC, key COLLATE NOCASE ASC"
            )
            return [dict(row) for row in await cursor.fetchall()]

    async def create_fact(self, key: str, value: str) -> dict[str, Any]:
        clean_key, clean_value = self._normalize(key, value)
        async with self.db.connect() as connection:
            cursor = await connection.execute("SELECT COUNT(*) AS count FROM memory_facts")
            row = await cursor.fetchone()
            if row["count"] >= self.max_facts:
                raise MemoryValidationError(f"Memory is limited to {self.max_facts} facts")
            cursor = await connection.execute(
                "SELECT id FROM memory_facts WHERE key = ? COLLATE NOCASE", (clean_key,)
            )
            if await cursor.fetchone():
                raise MemoryValidationError("A memory with this name already exists")
            fact_id = str(uuid.uuid4())
            try:
                await connection.execute(
                    "INSERT INTO memory_facts (id, key, value, source) VALUES (?, ?, ?, 'user')",
                    (fact_id, clean_key, clean_value),
                )
            except sqlite3.IntegrityError as exc:
                raise MemoryValidationError("A memory with this name already exists") from exc
        return next(fact for fact in await self.list_facts() if fact["id"] == fact_id)

    async def update_fact(self, fact_id: str, key: str, value: str) -> dict[str, Any]:
        clean_key, clean_value = self._normalize(key, value)
        async with self.db.connect() as connection:
            cursor = await connection.execute("SELECT id FROM memory_facts WHERE id = ?", (fact_id,))
            if not await cursor.fetchone():
                raise MemoryFactNotFound(fact_id)
            cursor = await connection.execute(
                "SELECT id FROM memory_facts WHERE key = ? COLLATE NOCASE AND id != ?",
                (clean_key, fact_id),
            )
            if await cursor.fetchone():
                raise MemoryValidationError("A memory with this name already exists")
            try:
                await connection.execute(
                    "UPDATE memory_facts SET key = ?, value = ?, updated_at = datetime('now') WHERE id = ?",
                    (clean_key, clean_value, fact_id),
                )
            except sqlite3.IntegrityError as exc:
                raise MemoryValidationError("A memory with this name already exists") from exc
        return next(fact for fact in await self.list_facts() if fact["id"] == fact_id)

    async def delete_fact(self, fact_id: str) -> bool:
        async with self.db.connect() as connection:
            cursor = await connection.execute("DELETE FROM memory_facts WHERE id = ?", (fact_id,))
            return cursor.rowcount > 0

    @classmethod
    def _tokens(cls, text: str) -> set[str]:
        return {
            token.casefold()
            for token in cls._token_pattern.findall(text)
            if len(token) > 1 and token.casefold() not in cls._stop_words
        }

    async def retrieve(self, query: str) -> list[dict[str, Any]]:
        query_tokens = self._tokens(query)
        if not query_tokens:
            return []
        facts = await self.list_facts()
        scored: list[tuple[float, dict[str, Any]]] = []
        for fact in facts:
            key_tokens = self._tokens(fact["key"])
            value_tokens = self._tokens(fact["value"])
            overlap_key = query_tokens.intersection(key_tokens)
            overlap_value = query_tokens.intersection(value_tokens)
            if not overlap_key and not overlap_value:
                continue
            score = 3 * len(overlap_key) + len(overlap_value)
            scored.append((float(score) / max(1, len(query_tokens)), fact))
        scored.sort(key=lambda item: (-item[0], item[1]["key"].casefold()))
        selected: list[dict[str, Any]] = []
        used_chars = 0
        for score, fact in scored[: self.max_context_facts]:
            excerpt = {**fact, "score": score}
            excerpt_chars = len(fact["key"]) + len(fact["value"])
            if used_chars + excerpt_chars > self.max_context_chars:
                continue
            selected.append(excerpt)
            used_chars += excerpt_chars
        return selected


memory_service = MemoryService()
