"""Search reputable model hubs and install verified, single-file GGUF artifacts."""

from __future__ import annotations

import asyncio
import hashlib
import re
import shutil
import time
from collections.abc import AsyncGenerator, Awaitable, Callable
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Any, Literal
from urllib.parse import quote, urljoin, urlsplit

import httpx

ModelSource = Literal["huggingface", "modelscope"]
MAX_MODEL_FILE_BYTES = 256 * 1024**3
_SHA256_PATTERN = re.compile(r"^[a-fA-F0-9]{64}$")
_REPOSITORY_PATTERN = re.compile(r"^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$")
_REVISION_PATTERN = re.compile(r"^[A-Za-z0-9_.-]+$")


@dataclass(frozen=True, slots=True)
class ModelArtifact:
    source: ModelSource
    repository_id: str
    revision: str
    filename: str
    model_name: str
    size_bytes: int | None
    sha256: str | None
    downloads: int | None = None
    likes: int | None = None
    license: str | None = None

    @property
    def artifact_id(self) -> str:
        return f"{self.source}:{self.repository_id}:{self.revision}:{self.filename}"

    def as_dict(self) -> dict[str, Any]:
        return {"id": self.artifact_id, **asdict(self)}


@dataclass(frozen=True, slots=True)
class SourceIssue:
    source: ModelSource
    error: str


class ModelCatalog:
    """Fan out to official model hubs; one unavailable hub never blocks another."""

    def __init__(self, timeout: float = 12.0) -> None:
        self.timeout = timeout

    async def search(
        self, query: str, limit: int = 8
    ) -> tuple[list[ModelArtifact], list[SourceIssue]]:
        normalized = query.strip()
        if len(normalized) < 2:
            return [], []
        limit = min(max(limit, 1), 20)
        results = await asyncio.gather(
            self._search_huggingface(normalized, limit),
            self._search_modelscope(normalized, limit),
            return_exceptions=True,
        )
        artifacts: list[ModelArtifact] = []
        issues: list[SourceIssue] = []
        for source, result in zip(("huggingface", "modelscope"), results, strict=True):
            if isinstance(result, asyncio.CancelledError):
                raise result
            if isinstance(result, Exception):
                issues.append(SourceIssue(source, self._safe_error(result)))
            else:
                artifacts.extend(result)
        artifacts.sort(
            key=lambda item: (item.downloads or 0, item.likes or 0), reverse=True
        )
        return artifacts[:limit], issues

    async def _search_huggingface(self, query: str, limit: int) -> list[ModelArtifact]:
        async with httpx.AsyncClient(
            timeout=self.timeout, follow_redirects=False
        ) as client:
            response = await client.get(
                "https://huggingface.co/api/models",
                params={
                    "search": query,
                    "filter": "gguf",
                    "limit": limit,
                    "sort": "downloads",
                    "direction": "-1",
                    "blobs": "true",
                    "full": "true",
                },
                headers={"user-agent": "MeshPilot/0.1 model-catalog"},
            )
            response.raise_for_status()
            payload = response.json()
        if not isinstance(payload, list):
            return []
        artifacts: list[ModelArtifact] = []
        for item in payload:
            if not isinstance(item, dict):
                continue
            repo_id = item.get("id")
            if not isinstance(repo_id, str) or not _REPOSITORY_PATTERN.fullmatch(
                repo_id
            ):
                continue
            revision = item.get("sha")
            if not isinstance(revision, str) or not _REVISION_PATTERN.fullmatch(
                revision
            ):
                revision = "main"
            siblings = item.get("siblings", [])
            if not isinstance(siblings, list):
                continue
            quant_files = self._choose_gguf_files(siblings, limit=2)
            for sibling in quant_files:
                filename = sibling[0]
                artifacts.append(
                    ModelArtifact(
                        source="huggingface",
                        repository_id=repo_id,
                        revision=revision,
                        filename=filename,
                        model_name=f"{repo_id} · {Path(filename).name}",
                        size_bytes=sibling[1],
                        sha256=sibling[2],
                        downloads=self._optional_int(item.get("downloads")),
                        likes=self._optional_int(item.get("likes")),
                        license=self._license(item),
                    )
                )
        return artifacts

    async def _search_modelscope(self, query: str, limit: int) -> list[ModelArtifact]:
        async with httpx.AsyncClient(
            timeout=self.timeout, follow_redirects=False
        ) as client:
            response = await client.get(
                "https://modelscope.cn/openapi/v1/models",
                params={"search": query, "sort": "downloads", "page_size": limit},
                headers={"user-agent": "MeshPilot/0.1 model-catalog"},
            )
            response.raise_for_status()
            payload = response.json()
            self._check_modelscope_status(payload)
            repos = self._modelscope_repositories(payload)

            async def list_files(repo_id: str, revision: str) -> list[dict[str, Any]]:
                file_response = await client.get(
                    f"https://modelscope.cn/api/v1/models/{quote(repo_id, safe='/')}/repo/files",
                    params={"Revision": revision, "Recursive": "true"},
                    headers={"user-agent": "MeshPilot/0.1 model-catalog"},
                )
                file_response.raise_for_status()
                file_payload = file_response.json()
                self._check_modelscope_status(file_payload)
                return self._modelscope_files(file_payload)

            file_lists = await asyncio.gather(
                *(list_files(repo_id, revision) for repo_id, revision, _ in repos),
                return_exceptions=True,
            )

        if repos and all(isinstance(result, Exception) for result in file_lists):
            raise RuntimeError("ModelScope could not return repository file listings")
        artifacts: list[ModelArtifact] = []
        for (repo_id, revision, repo_info), files_result in zip(
            repos, file_lists, strict=True
        ):
            if isinstance(files_result, asyncio.CancelledError):
                raise files_result
            if isinstance(files_result, Exception):
                continue
            for filename, size, digest in self._choose_gguf_files(
                files_result, limit=2
            ):
                artifacts.append(
                    ModelArtifact(
                        source="modelscope",
                        repository_id=repo_id,
                        revision=revision,
                        filename=filename,
                        model_name=f"{repo_id} · {Path(filename).name}",
                        size_bytes=size,
                        sha256=digest,
                        downloads=self._optional_int(
                            self._first(
                                repo_info, "Downloads", "downloads", "DownloadCount"
                            )
                        ),
                        likes=self._optional_int(
                            self._first(repo_info, "Likes", "likes", "LikeCount")
                        ),
                        license=self._license(repo_info),
                    )
                )
        return artifacts

    async def get_verified_artifact(
        self, source: ModelSource, repository_id: str, revision: str, filename: str
    ) -> ModelArtifact:
        self._validate_identifiers(repository_id, revision, filename)
        if source == "huggingface":
            endpoint = f"https://huggingface.co/api/models/{quote(repository_id, safe='/')}/tree/{quote(revision, safe='')}"
            params = {"recursive": "true", "expand": "true"}
            async with httpx.AsyncClient(
                timeout=self.timeout, follow_redirects=False
            ) as client:
                response = await client.get(
                    endpoint,
                    params=params,
                    headers={"user-agent": "MeshPilot/0.1 model-catalog"},
                )
                response.raise_for_status()
                files = response.json()
            candidates = self._huggingface_tree_files(files)
        else:
            endpoint = f"https://modelscope.cn/api/v1/models/{quote(repository_id, safe='/')}/repo/files"
            async with httpx.AsyncClient(
                timeout=self.timeout, follow_redirects=False
            ) as client:
                response = await client.get(
                    endpoint,
                    params={"Revision": revision, "Recursive": "true"},
                    headers={"user-agent": "MeshPilot/0.1 model-catalog"},
                )
                response.raise_for_status()
                payload = response.json()
                self._check_modelscope_status(payload)
                candidates = self._choose_gguf_files(
                    self._modelscope_files(payload), limit=100_000
                )
        match = next((entry for entry in candidates if entry[0] == filename), None)
        if match is None:
            raise ValueError(
                "This GGUF file is no longer present in the selected repository revision"
            )
        _, size, digest = match
        if size is None or size < 8 or size > MAX_MODEL_FILE_BYTES:
            raise ValueError("The model file has missing or unsafe size metadata")
        if digest is None:
            raise ValueError(
                "This hub did not provide a verifiable SHA-256 for the selected file"
            )
        return ModelArtifact(
            source,
            repository_id,
            revision,
            filename,
            f"{repository_id} · {Path(filename).name}",
            size,
            digest,
        )

    async def download(
        self,
        artifact: ModelArtifact,
        destination: Path,
        *,
        installer: Callable[[Path, ModelArtifact], Awaitable[None]],
    ) -> AsyncGenerator[dict[str, Any], None]:
        """Fetch only official-source artifacts, verify upstream SHA-256 and GGUF magic."""
        if artifact.sha256 is None or not _SHA256_PATTERN.fullmatch(artifact.sha256):
            yield {
                "type": "error",
                "message": "Download blocked: the source did not provide a verifiable SHA-256",
            }
            return
        partial_path = destination.with_suffix(destination.suffix + ".partial")
        url = self._download_url(artifact)
        downloaded = 0
        total = artifact.size_bytes
        digest = hashlib.sha256()
        last_report = 0.0
        try:
            destination.parent.mkdir(parents=True, exist_ok=True)
            if (
                total
                and shutil.disk_usage(destination.parent).free
                < total + 256 * 1024 * 1024
            ):
                raise OSError("Not enough free disk space for this model")
            async with httpx.AsyncClient(
                timeout=httpx.Timeout(connect=15.0, read=120.0, write=30.0, pool=15.0),
                follow_redirects=False,
            ) as client:
                response = await self._get_checked_redirects(
                    client, artifact.source, url
                )
                try:
                    response.raise_for_status()
                    response_length = self._optional_int(
                        response.headers.get("content-length")
                    )
                    if (
                        response_length is not None
                        and response_length > MAX_MODEL_FILE_BYTES
                    ):
                        raise ValueError(
                            "Model file exceeds the configured 256 GiB safety limit"
                        )
                    if (
                        total is not None
                        and response_length is not None
                        and total != response_length
                    ):
                        raise ValueError(
                            "Downloaded file size does not match the model hub metadata"
                        )
                    with partial_path.open("wb") as output:
                        async for chunk in response.aiter_bytes(chunk_size=1024 * 1024):
                            if not chunk:
                                continue
                            downloaded += len(chunk)
                            if downloaded > MAX_MODEL_FILE_BYTES or (
                                total is not None and downloaded > total
                            ):
                                raise ValueError(
                                    "Download exceeded the model file size reported by the source"
                                )
                            digest.update(chunk)
                            await asyncio.to_thread(output.write, chunk)
                            now = time.monotonic()
                            if now - last_report >= 0.5:
                                yield {
                                    "type": "progress",
                                    "downloaded_bytes": downloaded,
                                    "total_bytes": total,
                                    "percent": round(downloaded * 100 / total, 2)
                                    if total
                                    else None,
                                }
                                last_report = now
                    if total is not None and downloaded != total:
                        raise ValueError(
                            "Downloaded file size does not match the model hub metadata"
                        )
                    if downloaded < 8:
                        raise ValueError(
                            "Downloaded file is too small to be a valid GGUF model"
                        )
                    with partial_path.open("rb") as check_file:
                        if check_file.read(4) != b"GGUF":
                            raise ValueError(
                                "The downloaded file does not have a GGUF header"
                            )
                    actual_hash = digest.hexdigest()
                    if (
                        artifact.sha256
                        and actual_hash.casefold() != artifact.sha256.casefold()
                    ):
                        raise ValueError(
                            "SHA-256 verification failed; the file was discarded"
                        )
                finally:
                    await response.aclose()
            await installer(partial_path, artifact)
            yield {
                "type": "done",
                "path": str(destination),
                "downloaded_bytes": downloaded,
                "total_bytes": total,
                "percent": 100,
                "sha256": digest.hexdigest(),
            }
        except asyncio.CancelledError:
            partial_path.unlink(missing_ok=True)
            raise
        except (httpx.HTTPError, OSError, ValueError, RuntimeError) as exc:
            partial_path.unlink(missing_ok=True)
            yield {"type": "error", "message": self._safe_error(exc)}

    async def _get_checked_redirects(
        self, client: httpx.AsyncClient, source: ModelSource, url: str
    ) -> httpx.Response:
        current_url = url
        for _ in range(6):
            self._ensure_allowed_url(source, current_url)
            request = client.build_request("GET", current_url)
            response = await client.send(request, stream=True, follow_redirects=False)
            if response.status_code not in {301, 302, 303, 307, 308}:
                self._ensure_allowed_url(source, str(response.url))
                return response
            location = response.headers.get("location")
            await response.aclose()
            if not location:
                raise ValueError("Model source returned an invalid redirect")
            current_url = urljoin(current_url, location)
        raise ValueError("Model source exceeded the redirect limit")

    @staticmethod
    def _ensure_allowed_url(source: ModelSource, url: str) -> None:
        parsed = urlsplit(url)
        host = (parsed.hostname or "").casefold()
        allowed = {
            "huggingface": ("huggingface.co", "hf.co"),
            "modelscope": ("modelscope.cn", "modelscope.net"),
        }[source]
        if (
            parsed.scheme != "https"
            or parsed.username
            or parsed.password
            or not any(
                host == domain or host.endswith(f".{domain}") for domain in allowed
            )
        ):
            raise ValueError(
                "Download was blocked because the redirect left the selected official model hub"
            )

    @staticmethod
    def _download_url(artifact: ModelArtifact) -> str:
        repo = quote(artifact.repository_id, safe="/")
        revision = quote(artifact.revision, safe="")
        filename = quote(artifact.filename, safe="/")
        if artifact.source == "huggingface":
            return f"https://huggingface.co/{repo}/resolve/{revision}/{filename}?download=true"
        return f"https://modelscope.cn/models/{repo}/resolve/{revision}/{filename}"

    @classmethod
    def _choose_gguf_files(
        cls, files: list[dict[str, Any]], limit: int
    ) -> list[tuple[str, int | None, str | None]]:
        candidates: list[tuple[str, int | None, str | None]] = []
        for item in files:
            if not isinstance(item, dict):
                continue
            filename = cls._first(item, "rfilename", "Path", "path", "Name", "name")
            if not isinstance(filename, str) or not filename.casefold().endswith(
                ".gguf"
            ):
                continue
            base = Path(filename).name.casefold()
            if any(term in base for term in ("mmproj", "vision-projector", "mtp-")):
                continue
            size = cls._optional_int(
                cls._first(item, "size", "Size", "size_bytes", "SizeBytes")
            )
            if size is None:
                lfs = cls._first(item, "lfs", "Lfs")
                if isinstance(lfs, dict):
                    size = cls._optional_int(cls._first(lfs, "size", "Size"))
            lfs = cls._first(item, "lfs", "Lfs")
            digest = cls._extract_sha256(item, lfs)
            candidates.append((filename, size, digest))
        candidates.sort(key=cls._quant_priority)
        return candidates[:limit]

    @classmethod
    def _huggingface_tree_files(
        cls, payload: Any
    ) -> list[tuple[str, int | None, str | None]]:
        return (
            cls._choose_gguf_files(payload, limit=100_000)
            if isinstance(payload, list)
            else []
        )

    @classmethod
    def _check_modelscope_status(cls, payload: Any) -> None:
        if not isinstance(payload, dict):
            raise TypeError("ModelScope returned an unsupported catalog response")
        if payload.get("success") is False:
            raise RuntimeError("ModelScope rejected the catalog request")
        code = cls._first(payload, "Code", "code")
        if code is not None and str(code) not in {"0", "200"}:
            raise RuntimeError("ModelScope rejected the catalog request")

    @classmethod
    def _modelscope_repositories(
        cls, payload: Any
    ) -> list[tuple[str, str, dict[str, Any]]]:
        if not isinstance(payload, dict):
            return []
        data = cls._first(payload, "Data", "data")
        raw_items: Any = data
        if isinstance(data, dict):
            raw_items = cls._first(
                data, "Models", "models", "ModelList", "model_list", "Data"
            )
        if not isinstance(raw_items, list):
            return []
        repositories: list[tuple[str, str, dict[str, Any]]] = []
        for item in raw_items:
            if not isinstance(item, dict):
                continue
            repo_id = cls._first(
                item, "Path", "path", "ModelId", "model_id", "Id", "id", "Name"
            )
            if not isinstance(repo_id, str) or not _REPOSITORY_PATTERN.fullmatch(
                repo_id
            ):
                continue
            revision = cls._first(
                item, "Revision", "revision", "DefaultRevision", "default_revision"
            )
            if not isinstance(revision, str) or not _REVISION_PATTERN.fullmatch(
                revision
            ):
                revision = "master"
            repositories.append((repo_id, revision, item))
        return repositories

    @classmethod
    def _modelscope_files(cls, payload: Any) -> list[dict[str, Any]]:
        if not isinstance(payload, dict):
            return []
        data = cls._first(payload, "Data", "data")
        if isinstance(data, dict):
            data = cls._first(data, "Files", "files", "Trees", "trees", "Data", "data")
        return data if isinstance(data, list) else []

    @classmethod
    def _extract_sha256(cls, item: dict[str, Any], lfs: Any = None) -> str | None:
        for candidate in (item, lfs if isinstance(lfs, dict) else {}):
            value = cls._first(
                candidate, "sha256", "Sha256", "SHA256", "oid", "Oid", "hash", "Hash"
            )
            if isinstance(value, str):
                value = value.removeprefix("sha256:")
                if _SHA256_PATTERN.fullmatch(value):
                    return value
        return None

    @staticmethod
    def _quant_priority(
        candidate: tuple[str, int | None, str | None],
    ) -> tuple[int, int, str]:
        filename = Path(candidate[0]).name.casefold()
        preferred = (
            "q4_k_m",
            "q4_0",
            "q5_k_m",
            "q5_0",
            "q6_k",
            "q8_0",
            "iq4",
            "iq3",
            "q3_k_m",
        )
        priority = next(
            (index for index, marker in enumerate(preferred) if marker in filename),
            len(preferred),
        )
        return priority, candidate[1] or MAX_MODEL_FILE_BYTES, filename

    @staticmethod
    def _validate_identifiers(repository_id: str, revision: str, filename: str) -> None:
        if not _REPOSITORY_PATTERN.fullmatch(repository_id):
            raise ValueError("Invalid model repository identifier")
        if not _REVISION_PATTERN.fullmatch(revision):
            raise ValueError("Invalid model revision")
        if (
            not filename
            or filename.startswith("/")
            or ".." in Path(filename).parts
            or "\\" in filename
        ):
            raise ValueError("Invalid model filename")
        if not filename.casefold().endswith(".gguf"):
            raise ValueError(
                "Only single-file GGUF models are supported by this installer"
            )

    @staticmethod
    def _license(item: dict[str, Any]) -> str | None:
        card = item.get("cardData")
        if isinstance(card, dict):
            value = card.get("license")
            if isinstance(value, str):
                return value[:80]
        value = ModelCatalog._first(item, "License", "license")
        return value[:80] if isinstance(value, str) else None

    @staticmethod
    def _first(item: dict[str, Any], *keys: str) -> Any:
        for key in keys:
            if key in item:
                return item[key]
            lower_keys = {str(current).casefold(): current for current in item}
            if key.casefold() in lower_keys:
                return item[lower_keys[key.casefold()]]
        return None

    @staticmethod
    def _optional_int(value: Any) -> int | None:
        if isinstance(value, bool):
            return None
        if isinstance(value, int):
            return value
        if isinstance(value, str) and value.isdigit():
            return int(value)
        return None

    @staticmethod
    def _safe_error(error: BaseException) -> str:
        if isinstance(error, httpx.HTTPStatusError):
            return f"Hub returned HTTP {error.response.status_code}"
        if isinstance(error, httpx.TimeoutException):
            return "Hub request timed out"
        if isinstance(error, (OSError, httpx.HTTPError)):
            return "Could not reach the model hub"
        return str(error)[:240]


model_catalog = ModelCatalog()
