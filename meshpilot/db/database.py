"""SQLite connection and ordered schema migration management."""

from __future__ import annotations

import os
from contextlib import asynccontextmanager
from pathlib import Path
from typing import AsyncIterator

import aiosqlite
import sqlite_vec


def default_database_path() -> Path:
    """Return the per-user database path, with an environment override."""
    override = os.environ.get("MESHPILOT_DB")
    if override:
        return Path(override).expanduser()
    data_home = Path(os.environ.get("XDG_DATA_HOME", Path.home() / ".local" / "share"))
    return data_home / "meshpilot" / "meshpilot.db"


class Database:
    """Small async SQLite manager; each connection uses WAL and FK enforcement."""

    def __init__(self, path: Path | str | None = None) -> None:
        self.path = Path(path).expanduser() if path is not None else default_database_path()
        self.migrations_dir = Path(__file__).parent / "migrations"

    @asynccontextmanager
    async def connect(self) -> AsyncIterator[aiosqlite.Connection]:
        """Yield a configured connection and commit successful work."""
        self.path.parent.mkdir(parents=True, exist_ok=True)
        async with aiosqlite.connect(self.path) as connection:
            connection.row_factory = aiosqlite.Row
            await connection.execute("PRAGMA journal_mode=WAL;")
            await connection.execute("PRAGMA foreign_keys=ON;")
            # SQLite may disable extension loading by default (notably in newer
            # system builds). Enable it only while loading the trusted sqlite-vec
            # binary, then immediately turn it off for all application queries.
            await connection.enable_load_extension(True)
            try:
                await connection._execute(sqlite_vec.load, connection._conn)
            finally:
                await connection.enable_load_extension(False)
            try:
                yield connection
                await connection.commit()
            except BaseException:
                await connection.rollback()
                raise

    async def initialize(self) -> None:
        """Create the migration ledger and apply SQL files in lexical order."""
        async with self.connect() as connection:
            # Apply the full schema, including the optional-use vector table.
            await connection.execute(
                "CREATE TABLE IF NOT EXISTS schema_migrations "
                "(name TEXT PRIMARY KEY, applied_at TEXT NOT NULL DEFAULT (datetime('now')));"
            )
            cursor = await connection.execute("SELECT name FROM schema_migrations")
            applied = {row["name"] for row in await cursor.fetchall()}
            for migration in sorted(self.migrations_dir.glob("*.sql")):
                if migration.name in applied:
                    continue
                sql = migration.read_text(encoding="utf-8")
                await connection.executescript(sql)
                await connection.execute(
                    "INSERT INTO schema_migrations (name) VALUES (?)", (migration.name,)
                )


database = Database()
