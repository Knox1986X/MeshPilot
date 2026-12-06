"""Optional SearXNG-backed web search with a small SQLite TTL cache."""

from __future__ import annotations

import hashlib
import html
import json
import re
from typing import Any
from urllib.parse import urlsplit

import httpx

from meshpilot.db.database import Database, database
from meshpilot.llm.runtime import get_provider_setting


class SearchUnavailable(RuntimeError):
    """Raised when web search is disabled or its configured service is offline."""


class SearchService:
    """Query a user-configured SearXNG instance; never fetch result pages directly."""

    cache_ttl_seconds = 15 * 60
    max_results = 10
    request_timeout_seconds = 12.0

    def __init__(self, db: Database = database) -> None:
        self.db = db

    @property
    def base_url(self) -> str:
        return get_provider_setting("searxng_url").strip().rstrip("/")

    @staticmethod
    def _normalize_query(query: str) -> str:
        normalized = " ".join(query.split())
        if len(normalized) < 2:
            raise ValueError("Search query must contain at least two characters")
        if len(normalized) > 512:
            raise ValueError("Search query cannot exceed 512 characters")
        return normalized

    @staticmethod
    def _query_hash(query: str) -> str:
        return hashlib.sha256(query.casefold().encode("utf-8")).hexdigest()

    async def _cached(self, query: str, max_results: int) -> list[dict[str, str]] | None:
        async with self.db.connect() as connection:
            cursor = await connection.execute(
                "SELECT results FROM search_cache "
                "WHERE query_hash = ? AND created_at >= datetime('now', ?)",
                (self._query_hash(query), f"-{self.cache_ttl_seconds} seconds"),
            )
            row = await cursor.fetchone()
        if row is None:
            return None
        try:
            results = json.loads(row["results"])
        except (TypeError, ValueError):
            return None
        if not isinstance(results, list):
            return None
        return results[:max_results]

    @staticmethod
    def _clean_snippet(value: Any) -> str:
        text = html.unescape(str(value or ""))
        text = re.sub(r"<[^>]*>", " ", text)
        return " ".join(text.split())[:1200]

    @classmethod
    def _normalize_results(cls, payload: dict[str, Any], max_results: int) -> list[dict[str, str]]:
        raw_results = payload.get("results", [])
        if not isinstance(raw_results, list):
            return []
        normalized: list[dict[str, str]] = []
        seen_urls: set[str] = set()
        for raw in raw_results:
            if not isinstance(raw, dict):
                continue
            url = str(raw.get("url", "")).strip()
            if len(url) > 2048 or any(ord(character) < 32 for character in url):
                continue
            try:
                parsed = urlsplit(url)
                hostname = parsed.hostname
            except ValueError:
                continue
            if parsed.scheme not in {"http", "https"} or not hostname or parsed.username or parsed.password:
                continue
            if url in seen_urls:
                continue
            seen_urls.add(url)
            title = cls._clean_snippet(raw.get("title"))[:300] or parsed.hostname
            snippet = cls._clean_snippet(raw.get("content", raw.get("snippet", "")))
            normalized.append({"title": title, "url": url, "snippet": snippet})
            if len(normalized) >= min(max_results, cls.max_results):
                break
        return normalized

    async def search(self, query: str, *, max_results: int = 5) -> tuple[list[dict[str, str]], bool]:
        """Return sanitized result snippets and whether they came from cache."""
        normalized_query = self._normalize_query(query)
        max_results = max(1, min(int(max_results), self.max_results))
        cached = await self._cached(normalized_query, max_results)
        if cached is not None:
            return cached, True
        if not self.base_url:
            raise SearchUnavailable("Web search is disabled. Configure a SearXNG URL in Settings.")
        try:
            async with httpx.AsyncClient(timeout=self.request_timeout_seconds) as client:
                response = await client.get(
                    f"{self.base_url}/search",
                    params={
                        "q": normalized_query,
                        "format": "json",
                        "categories": "general",
                        "safesearch": 1,
                    },
                )
            if not response.is_success:
                raise SearchUnavailable(f"SearXNG returned HTTP {response.status_code}")
            payload = response.json()
        except SearchUnavailable:
            raise
        except (httpx.HTTPError, ValueError) as exc:
            raise SearchUnavailable(f"SearXNG request failed ({exc.__class__.__name__})") from exc
        if not isinstance(payload, dict):
            raise SearchUnavailable("SearXNG returned an invalid response")
        results = self._normalize_results(payload, max_results)
        async with self.db.connect() as connection:
            await connection.execute(
                "INSERT INTO search_cache (query_hash, query, results, created_at) "
                "VALUES (?, ?, ?, datetime('now')) "
                "ON CONFLICT(query_hash) DO UPDATE SET query = excluded.query, "
                "results = excluded.results, created_at = datetime('now')",
                (self._query_hash(normalized_query), normalized_query, json.dumps(results, ensure_ascii=False)),
            )
            await connection.execute(
                "DELETE FROM search_cache WHERE created_at < datetime('now', ?)",
                (f"-{self.cache_ttl_seconds * 4} seconds",),
            )
        return results, False

    async def health(self) -> tuple[bool, str | None]:
        """Check only the SearXNG instance root; do not issue a search query."""
        if not self.base_url:
            return False, "SearXNG URL is not configured"
        try:
            async with httpx.AsyncClient(timeout=4.0) as client:
                response = await client.get(self.base_url)
            if response.is_success:
                return True, None
            return False, f"SearXNG returned HTTP {response.status_code}"
        except httpx.HTTPError as exc:
            return False, f"SearXNG connection failed ({exc.__class__.__name__})"

    async def cache_entries(self, limit: int = 30) -> list[dict[str, Any]]:
        async with self.db.connect() as connection:
            cursor = await connection.execute(
                "SELECT query, results, created_at FROM search_cache "
                "ORDER BY created_at DESC LIMIT ?",
                (max(1, min(limit, 100)),),
            )
            rows = await cursor.fetchall()
        entries: list[dict[str, Any]] = []
        for row in rows:
            try:
                results = json.loads(row["results"])
            except (TypeError, ValueError):
                results = []
            entries.append({"query": row["query"], "results": results, "created_at": row["created_at"]})
        return entries

    async def clear_cache(self) -> int:
        async with self.db.connect() as connection:
            cursor = await connection.execute("DELETE FROM search_cache")
        return cursor.rowcount


search_service = SearchService()
