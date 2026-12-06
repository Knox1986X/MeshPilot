"""Local document parsing, chunking, CPU embeddings, and hybrid retrieval."""

from __future__ import annotations

import asyncio
import html
import io
import logging
import re
import sqlite3
import uuid
import zipfile
from collections.abc import Sequence
from html.parser import HTMLParser
from pathlib import Path
from threading import Lock
from typing import Any

import sqlite_vec
from rank_bm25 import BM25Okapi

from meshpilot.db.database import Database, database

LOGGER = logging.getLogger("meshpilot.rag")
EMBEDDING_REPOSITORY = "sentence-transformers/all-MiniLM-L6-v2"
EMBEDDING_DIMENSION = 384
ALLOWED_EXTENSIONS = {".txt", ".md", ".markdown", ".pdf", ".docx", ".html", ".htm"}


class HTMLTextParser(HTMLParser):
    """Small dependency-free HTML text fallback."""

    def __init__(self) -> None:
        super().__init__(convert_charrefs=True)
        self.parts: list[str] = []
        self._hidden_depth = 0

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        if tag.casefold() in {"script", "style", "noscript", "svg"}:
            self._hidden_depth += 1
        elif tag.casefold() in {"p", "div", "br", "li", "h1", "h2", "h3"} and self.parts:
            self.parts.append("\n")

    def handle_endtag(self, tag: str) -> None:
        if tag.casefold() in {"script", "style", "noscript", "svg"} and self._hidden_depth:
            self._hidden_depth -= 1

    def handle_data(self, data: str) -> None:
        if not self._hidden_depth:
            self.parts.append(data)


def extract_document_text(filename: str, data: bytes) -> str:
    """Extract text from supported local document formats without OCR/network."""
    extension = Path(filename.replace("\\", "/")).suffix.casefold()
    if extension not in ALLOWED_EXTENSIONS:
        raise ValueError(f"Unsupported document type '{extension or '(none)'}'")
    if extension in {".txt", ".md", ".markdown"}:
        try:
            text = data.decode("utf-8-sig")
        except UnicodeDecodeError as exc:
            raise ValueError("Text documents must be UTF-8 encoded") from exc
    elif extension in {".html", ".htm"}:
        try:
            source = data.decode("utf-8-sig")
        except UnicodeDecodeError as exc:
            raise ValueError("HTML documents must be UTF-8 encoded") from exc
        text = ""
        try:
            import trafilatura

            text = trafilatura.extract(source) or ""
        except Exception:
            text = ""
        if not text:
            parser = HTMLTextParser()
            parser.feed(source)
            text = " ".join(parser.parts)
    elif extension == ".pdf":
        try:
            import pymupdf

            with pymupdf.open(stream=data, filetype="pdf") as document:
                if document.page_count > 500:
                    raise ValueError("PDF exceeds the 500-page indexing limit")
                text = "\n\n".join(page.get_text("text") for page in document)
        except Exception as exc:
            raise ValueError("Could not parse the PDF document") from exc
    else:
        try:
            with zipfile.ZipFile(io.BytesIO(data)) as archive:
                entries = archive.infolist()
                total_uncompressed = sum(entry.file_size for entry in entries)
                if len(entries) > 5000 or total_uncompressed > 100 * 1024 * 1024:
                    raise ValueError("DOCX archive exceeds safe indexing limits")
                if any(entry.file_size > 1_000_000 and entry.compress_size == 0 for entry in entries):
                    raise ValueError("DOCX archive contains an invalid compressed member")
            from docx import Document

            document = Document(io.BytesIO(data))
            text = "\n".join(paragraph.text for paragraph in document.paragraphs)
            table_text = [cell.text for table in document.tables for row in table.rows for cell in row.cells]
            if table_text:
                text += "\n" + "\n".join(table_text)
        except Exception as exc:
            raise ValueError("Could not parse the DOCX document") from exc
    normalized = "\n".join(line.rstrip() for line in text.replace("\x00", "").splitlines()).strip()
    if not normalized:
        raise ValueError("The document contains no extractable text")
    return normalized


def chunk_text(text: str, *, chunk_size: int = 1000, overlap: int = 160) -> list[str]:
    """Split normalized text into overlapping chunks with whitespace boundaries."""
    if chunk_size < 100 or overlap < 0 or overlap >= chunk_size:
        raise ValueError("Chunk size must be >= 100 and overlap must be smaller than the chunk size")
    normalized = re.sub(r"[ \t]+", " ", text).strip()
    chunks: list[str] = []
    start = 0
    while start < len(normalized):
        end = min(len(normalized), start + chunk_size)
        if end < len(normalized):
            boundary = max(
                normalized.rfind("\n", start + chunk_size // 2, end),
                normalized.rfind(" ", start + chunk_size // 2, end),
            )
            if boundary > start:
                end = boundary
        piece = normalized[start:end].strip()
        if piece:
            chunks.append(piece)
        if end >= len(normalized):
            break
        start = max(start + 1, end - overlap)
    return chunks


def _tokenize(text: str) -> list[str]:
    return re.findall(r"[\w'-]+", text.casefold(), flags=re.UNICODE)


class LocalCPUEmbedder:
    """Lazily use a cached MiniLM model on CPU; never download model files."""

    def __init__(self) -> None:
        self._model: Any | None = None
        self._load_attempted = False
        self._load_lock = Lock()
        self.last_error: str | None = None

    @property
    def loaded(self) -> bool:
        return self._model is not None

    def _load_model(self) -> Any | None:
        if self._model is not None or self._load_attempted:
            return self._model
        with self._load_lock:
            if self._model is not None or self._load_attempted:
                return self._model
            self._load_attempted = True
            try:
                from huggingface_hub import snapshot_download
                from sentence_transformers import SentenceTransformer

                model_path = snapshot_download(
                    repo_id=EMBEDDING_REPOSITORY,
                    local_files_only=True,
                )
                model = SentenceTransformer(str(model_path), device="cpu")
                if model.get_sentence_embedding_dimension() != EMBEDDING_DIMENSION:
                    raise ValueError("Cached embedding model must produce 384-dimensional vectors")
                self._model = model
                self.last_error = None
            except Exception as exc:
                self.last_error = exc.__class__.__name__
                LOGGER.info("Local embedding model unavailable; using BM25-only retrieval (%s)", self.last_error)
            return self._model

    def _encode_sync(self, texts: Sequence[str]) -> list[list[float]] | None:
        model = self._load_model()
        if model is None:
            return None
        try:
            vectors = model.encode(
                list(texts),
                device="cpu",
                convert_to_numpy=True,
                normalize_embeddings=True,
                show_progress_bar=False,
            )
            result = vectors.tolist() if hasattr(vectors, "tolist") else list(vectors)
            if len(result) != len(texts) or any(len(vector) != EMBEDDING_DIMENSION for vector in result):
                self.last_error = "InvalidEmbeddingDimensions"
                return None
            return [[float(value) for value in vector] for vector in result]
        except Exception as exc:
            self.last_error = exc.__class__.__name__
            LOGGER.warning("CPU embedding failed; using lexical retrieval (%s)", self.last_error)
            return None

    async def embed(self, texts: Sequence[str]) -> list[list[float]] | None:
        if not texts:
            return []
        return await asyncio.to_thread(self._encode_sync, texts)


class RAGService:
    """Manage local documents and hybrid BM25/sqlite-vec retrieval."""

    max_document_bytes = 15 * 1024 * 1024
    max_chunks_per_document = 20_000

    def __init__(self, db: Database = database, embedder: LocalCPUEmbedder | None = None) -> None:
        self.db = db
        self.embedder = embedder or LocalCPUEmbedder()

    @staticmethod
    def normalize_collection(collection: str | None) -> str:
        normalized = " ".join((collection or "default").split()).strip() or "default"
        if len(normalized) > 64 or not re.fullmatch(r"[\w .-]+", normalized, flags=re.UNICODE):
            raise ValueError("Collection names may contain letters, numbers, spaces, dots, dashes, and underscores (max 64 characters)")
        return normalized

    async def ingest(self, filename: str, data: bytes, *, mime_type: str | None = None, collection: str = "default") -> dict[str, Any]:
        if not data:
            raise ValueError("The uploaded document is empty")
        if len(data) > self.max_document_bytes:
            raise ValueError("Document exceeds the 15 MiB upload limit")
        safe_filename = Path(filename.replace("\\", "/")).name.strip()
        if not safe_filename or len(safe_filename) > 255:
            raise ValueError("Invalid document filename")
        normalized_collection = self.normalize_collection(collection)
        text = await asyncio.to_thread(extract_document_text, safe_filename, data)
        chunks = chunk_text(text)
        if len(chunks) > self.max_chunks_per_document:
            raise ValueError("Document creates too many chunks to index")
        vectors = await self.embedder.embed(chunks)
        if vectors is not None and (
            len(vectors) != len(chunks)
            or any(len(vector) != EMBEDDING_DIMENSION for vector in vectors)
        ):
            vectors = None
        document_id = str(uuid.uuid4())
        chunk_ids = [str(uuid.uuid4()) for _ in chunks]
        token_counts = [len(_tokenize(chunk)) for chunk in chunks]
        async with self.db.connect() as connection:
            await connection.execute(
                "INSERT INTO documents (id, filename, collection, mime_type, size_bytes, chunk_count) "
                "VALUES (?, ?, ?, ?, ?, ?)",
                (document_id, safe_filename, normalized_collection, mime_type, len(data), len(chunks)),
            )
            await connection.executemany(
                "INSERT INTO chunks (id, document_id, content, chunk_index, token_count) VALUES (?, ?, ?, ?, ?)",
                [
                    (chunk_id, document_id, content, index, token_counts[index])
                    for index, (chunk_id, content) in enumerate(zip(chunk_ids, chunks, strict=True))
                ],
            )
            if vectors is not None:
                await connection.executemany(
                    "INSERT INTO chunks_vec (chunk_id, embedding) VALUES (?, ?)",
                    [
                        (chunk_ids[index], sqlite_vec.serialize_float32(vector))
                        for index, vector in enumerate(vectors)
                    ],
                )
            cursor = await connection.execute(
                "SELECT id, filename, collection, mime_type, size_bytes, chunk_count, created_at "
                "FROM documents WHERE id = ?",
                (document_id,),
            )
            row = await cursor.fetchone()
        return {**dict(row), "semantic_indexed": vectors is not None}

    async def list_documents(self, collection: str | None = None) -> list[dict[str, Any]]:
        async with self.db.connect() as connection:
            if collection:
                cursor = await connection.execute(
                    "SELECT id, filename, collection, mime_type, size_bytes, chunk_count, created_at "
                    "FROM documents WHERE collection = ? ORDER BY created_at DESC",
                    (self.normalize_collection(collection),),
                )
            else:
                cursor = await connection.execute(
                    "SELECT id, filename, collection, mime_type, size_bytes, chunk_count, created_at "
                    "FROM documents ORDER BY created_at DESC"
                )
            rows = await cursor.fetchall()
        return [dict(row) for row in rows]

    async def list_collections(self) -> list[str]:
        async with self.db.connect() as connection:
            cursor = await connection.execute("SELECT DISTINCT collection FROM documents ORDER BY collection")
            rows = await cursor.fetchall()
        return [str(row["collection"]) for row in rows]

    async def delete_document(self, document_id: str) -> bool:
        async with self.db.connect() as connection:
            cursor = await connection.execute("SELECT id FROM chunks WHERE document_id = ?", (document_id,))
            chunk_ids = [row["id"] for row in await cursor.fetchall()]
            if chunk_ids:
                await connection.executemany("DELETE FROM chunks_vec WHERE chunk_id = ?", [(item,) for item in chunk_ids])
            cursor = await connection.execute("DELETE FROM documents WHERE id = ?", (document_id,))
            return cursor.rowcount > 0

    async def retrieve(self, query: str, *, collection: str | None = None, top_k: int = 5) -> list[dict[str, Any]]:
        normalized_query = " ".join(query.split())
        if len(normalized_query) < 2 or len(normalized_query) > 4096:
            raise ValueError("Knowledge search query must be between 2 and 4096 characters")
        top_k = max(1, min(int(top_k), 10))
        normalized_collection = self.normalize_collection(collection) if collection else None
        async with self.db.connect() as connection:
            if normalized_collection:
                cursor = await connection.execute(
                    "SELECT chunks.id, chunks.document_id, chunks.content, chunks.chunk_index, "
                    "documents.filename, documents.collection "
                    "FROM chunks JOIN documents ON documents.id = chunks.document_id "
                    "WHERE documents.collection = ?",
                    (normalized_collection,),
                )
            else:
                cursor = await connection.execute(
                    "SELECT chunks.id, chunks.document_id, chunks.content, chunks.chunk_index, "
                    "documents.filename, documents.collection "
                    "FROM chunks JOIN documents ON documents.id = chunks.document_id"
                )
            rows = await cursor.fetchall()
        chunks = [dict(row) for row in rows]
        tokenized_chunks = [_tokenize(item["content"]) for item in chunks]
        if not chunks or not any(tokenized_chunks):
            return []
        query_tokens = _tokenize(normalized_query)
        if not query_tokens:
            return []
        lexical_scores = [
            float(score)
            for score in BM25Okapi(tokenized_chunks).get_scores(query_tokens)
        ]
        if not any(score > 0 for score in lexical_scores):
            query_terms = set(query_tokens)
            lexical_scores = [
                float(len(query_terms.intersection(set(document_tokens))))
                for document_tokens in tokenized_chunks
            ]
        query_vectors = await self.embedder.embed([normalized_query])
        vector_scores: dict[str, float] = {}
        if query_vectors:
            try:
                async with self.db.connect() as connection:
                    vector_cursor = await connection.execute(
                        "SELECT chunk_id, distance FROM chunks_vec WHERE embedding MATCH ? AND k = ?",
                        (
                            sqlite_vec.serialize_float32(query_vectors[0]),
                            min(len(chunks), max(50, top_k * 8)),
                        ),
                    )
                    vector_rows = await vector_cursor.fetchall()
                vector_scores = {str(row["chunk_id"]): float(row["distance"]) for row in vector_rows}
            except (sqlite3.Error, ValueError) as exc:
                LOGGER.debug("Vector search unavailable, retaining BM25 retrieval (%s)", exc.__class__.__name__)

        if not any(score > 0 for score in lexical_scores) and not vector_scores:
            return []
        lexical_min = min(lexical_scores, default=0.0)
        lexical_max = max(lexical_scores, default=0.0)
        if lexical_max > lexical_min:
            lexical_normalized = [(score - lexical_min) / (lexical_max - lexical_min) for score in lexical_scores]
        elif lexical_max > 0:
            lexical_normalized = [1.0] * len(lexical_scores)
        else:
            lexical_normalized = [0.0] * len(lexical_scores)

        distances = list(vector_scores.values())
        distance_min = min(distances, default=0.0)
        distance_max = max(distances, default=0.0)
        ranked: list[dict[str, Any]] = []
        for index, chunk in enumerate(chunks):
            distance = vector_scores.get(str(chunk["id"]))
            vector_similarity = 0.0
            if distance is not None:
                vector_similarity = 1.0 if distance_max <= distance_min else 1.0 - (distance - distance_min) / (distance_max - distance_min)
            has_vectors = bool(vector_scores)
            score = 0.65 * vector_similarity + 0.35 * lexical_normalized[index] if has_vectors else lexical_normalized[index]
            ranked.append({
                "document_id": chunk["document_id"],
                "filename": chunk["filename"],
                "collection": chunk["collection"],
                "chunk_index": chunk["chunk_index"],
                "content": chunk["content"],
                "score": round(float(score), 6),
            })
        ranked.sort(key=lambda item: item["score"], reverse=True)
        return [item for item in ranked[:top_k] if item["score"] > 0]

    async def status(self) -> dict[str, Any]:
        async with self.db.connect() as connection:
            cursor = await connection.execute(
                "SELECT COUNT(*) AS document_count, COALESCE(SUM(chunk_count), 0) AS chunk_count FROM documents"
            )
            row = await cursor.fetchone()
            cursor = await connection.execute("SELECT COUNT(*) AS vector_count FROM chunks_vec")
            vectors = await cursor.fetchone()
        return {
            "document_count": int(row["document_count"]),
            "chunk_count": int(row["chunk_count"]),
            "vector_count": int(vectors["vector_count"]),
            "semantic_model_loaded": self.embedder.loaded,
            "lexical_search": True,
        }


rag_service = RAGService()
