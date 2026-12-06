"""Persistent chat and message operations backed by SQLite."""

from __future__ import annotations

import re
import uuid
from typing import Any

from meshpilot.db.database import Database, database
from meshpilot.llm.router import AllProvidersFailed, LLMRouter, llm_router


class ChatNotFoundError(LookupError):
    """Raised when a requested chat or message does not exist."""


class ChatService:
    """CRUD service for chats, messages, and automatically generated titles."""

    def __init__(self, db: Database = database, router: LLMRouter = llm_router) -> None:
        self.db = db
        self.router = router

    async def create_chat(self, title: str = "New Chat") -> dict[str, Any]:
        chat_id = str(uuid.uuid4())
        async with self.db.connect() as connection:
            await connection.execute("INSERT INTO chats (id, title) VALUES (?, ?)", (chat_id, title))
            cursor = await connection.execute(
                "SELECT id, title, created_at, updated_at FROM chats WHERE id = ?", (chat_id,)
            )
            row = await cursor.fetchone()
        return dict(row)

    async def add_message(
        self,
        chat_id: str,
        role: str,
        content: str,
        provider: str | None = None,
        model: str | None = None,
        tokens_in: int | None = None,
        tokens_out: int | None = None,
        latency_ms: int | None = None,
        sources: list[dict[str, Any]] | None = None,
    ) -> dict[str, Any]:
        message_id = str(uuid.uuid4())
        async with self.db.connect() as connection:
            cursor = await connection.execute("SELECT 1 FROM chats WHERE id = ?", (chat_id,))
            if await cursor.fetchone() is None:
                raise ChatNotFoundError(f"Chat '{chat_id}' was not found")
            await connection.execute(
                """INSERT INTO messages
                   (id, chat_id, role, content, provider, model, tokens_in, tokens_out, latency_ms)
                   VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)""",
                (message_id, chat_id, role, content, provider, model, tokens_in, tokens_out, latency_ms),
            )
            if sources:
                await connection.executemany(
                    "INSERT INTO message_sources "
                    "(message_id, source_index, title, url, snippet, source_kind, document_id, chunk_index) "
                    "VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
                    [
                        (
                            message_id,
                            index,
                            source["title"],
                            source.get("url", ""),
                            source["snippet"],
                            source.get("kind", "web"),
                            source.get("document_id"),
                            source.get("chunk_index"),
                        )
                        for index, source in enumerate(sources)
                    ],
                )
            await connection.execute(
                "UPDATE chats SET updated_at = datetime('now') WHERE id = ?", (chat_id,)
            )
            cursor = await connection.execute("SELECT * FROM messages WHERE id = ?", (message_id,))
            row = await cursor.fetchone()
        return dict(row)

    async def get_history(self, chat_id: str) -> list[dict[str, Any]]:
        async with self.db.connect() as connection:
            cursor = await connection.execute("SELECT 1 FROM chats WHERE id = ?", (chat_id,))
            if await cursor.fetchone() is None:
                raise ChatNotFoundError(f"Chat '{chat_id}' was not found")
            cursor = await connection.execute(
                "SELECT * FROM messages WHERE chat_id = ? ORDER BY rowid ASC", (chat_id,)
            )
            rows = await cursor.fetchall()
            message_ids = [row["id"] for row in rows]
            sources_by_message: dict[str, list[dict[str, str]]] = {message_id: [] for message_id in message_ids}
            if message_ids:
                cursor = await connection.execute(
                    "SELECT sources.message_id, sources.title, sources.url, sources.snippet, "
                    "sources.source_kind, sources.document_id, sources.chunk_index "
                    "FROM message_sources AS sources JOIN messages ON messages.id = sources.message_id "
                    "WHERE messages.chat_id = ? ORDER BY messages.rowid, sources.source_index",
                    (chat_id,),
                )
                for source in await cursor.fetchall():
                    sources_by_message[source["message_id"]].append({
                        "title": source["title"],
                        "url": source["url"],
                        "snippet": source["snippet"],
                        "kind": source["source_kind"],
                        "document_id": source["document_id"],
                        "chunk_index": source["chunk_index"],
                    })
        return [{**dict(row), "sources": sources_by_message[row["id"]]} for row in rows]

    async def list_chats(self) -> list[dict[str, Any]]:
        async with self.db.connect() as connection:
            cursor = await connection.execute(
                "SELECT id, title, created_at, updated_at FROM chats ORDER BY updated_at DESC, rowid DESC"
            )
            rows = await cursor.fetchall()
        return [dict(row) for row in rows]

    async def get_chat(self, chat_id: str) -> dict[str, Any]:
        async with self.db.connect() as connection:
            cursor = await connection.execute(
                "SELECT id, title, created_at, updated_at FROM chats WHERE id = ?", (chat_id,)
            )
            row = await cursor.fetchone()
        if row is None:
            raise ChatNotFoundError(f"Chat '{chat_id}' was not found")
        return {**dict(row), "messages": await self.get_history(chat_id)}

    async def update_title(self, chat_id: str, title: str) -> dict[str, Any]:
        normalized_title = " ".join(title.split()).strip()
        if not normalized_title:
            raise ValueError("Chat title cannot be empty")
        async with self.db.connect() as connection:
            cursor = await connection.execute(
                "UPDATE chats SET title = ?, updated_at = datetime('now') WHERE id = ?",
                (normalized_title[:120], chat_id),
            )
            if cursor.rowcount == 0:
                raise ChatNotFoundError(f"Chat '{chat_id}' was not found")
            cursor = await connection.execute(
                "SELECT id, title, created_at, updated_at FROM chats WHERE id = ?", (chat_id,)
            )
            row = await cursor.fetchone()
        return dict(row)

    async def delete_chat(self, chat_id: str) -> bool:
        async with self.db.connect() as connection:
            cursor = await connection.execute("DELETE FROM chats WHERE id = ?", (chat_id,))
        return cursor.rowcount > 0

    async def truncate_from(self, chat_id: str, message_id: str) -> None:
        async with self.db.connect() as connection:
            cursor = await connection.execute(
                "SELECT rowid, role FROM messages WHERE id = ? AND chat_id = ?", (message_id, chat_id)
            )
            row = await cursor.fetchone()
            if row is None or row["role"] != "user":
                raise ChatNotFoundError("The user message to edit was not found in this chat")
            await connection.execute(
                "DELETE FROM messages WHERE chat_id = ? AND rowid >= ?", (chat_id, row["rowid"])
            )
            await connection.execute(
                "UPDATE chats SET updated_at = datetime('now') WHERE id = ?", (chat_id,)
            )

    async def delete_message(self, chat_id: str, message_id: str) -> None:
        async with self.db.connect() as connection:
            cursor = await connection.execute(
                "DELETE FROM messages WHERE id = ? AND chat_id = ?", (message_id, chat_id)
            )
            if cursor.rowcount == 0:
                raise ChatNotFoundError("The message was not found in this chat")
            await connection.execute(
                "UPDATE chats SET updated_at = datetime('now') WHERE id = ?", (chat_id,)
            )

    async def auto_title(self, chat_id: str, user_message: str | None = None) -> str:
        """Ask the primary available provider for a short title, then persist it."""
        if not user_message:
            history = await self.get_history(chat_id)
            user_message = next((item["content"] for item in history if item["role"] == "user"), "")
        if not user_message.strip():
            return (await self.get_chat(chat_id))["title"]

        title = ""
        try:
            response = await self.router.complete(
                [
                    {"role": "system", "content": "Write a concise title of no more than five words for this conversation. Return only the title."},
                    {"role": "user", "content": user_message[:2000]},
                ],
                max_tokens=32,
            )
            title = re.sub(r"^[\s\"'`#]+|[\s\"'`#]+$", "", response["content"])
            title = " ".join(title.split()[:5])
        except (AllProvidersFailed, KeyError, ValueError):
            title = ""
        if not title:
            title = " ".join(user_message.split()[:5]).strip(" ?!.,:;") or "New Chat"
        return (await self.update_title(chat_id, title))["title"]
