"""Validated request and response models for the Phase 2 API."""

from typing import Literal

from pydantic import BaseModel, Field


class SearchResult(BaseModel):
    title: str = Field(max_length=300)
    url: str = Field(default="", max_length=2048)
    snippet: str = Field(max_length=1200)
    kind: Literal["web", "document"] = "web"
    document_id: str | None = None
    chunk_index: int | None = None


class SearchRequest(BaseModel):
    query: str = Field(min_length=2, max_length=512)
    max_results: int = Field(default=5, ge=1, le=10)


class SearchResponse(BaseModel):
    query: str
    results: list[SearchResult]
    cached: bool


class SearchCacheEntry(BaseModel):
    query: str
    results: list[SearchResult]
    created_at: str


class SearchCacheResponse(BaseModel):
    entries: list[SearchCacheEntry]


class SearchHealthResponse(BaseModel):
    configured: bool
    healthy: bool
    error: str | None = None


class DocumentResponse(BaseModel):
    id: str
    filename: str
    collection: str
    mime_type: str | None = None
    size_bytes: int
    chunk_count: int
    created_at: str
    semantic_indexed: bool = False


class DocumentListResponse(BaseModel):
    documents: list[DocumentResponse]


class DocumentCollectionsResponse(BaseModel):
    collections: list[str]


class DocumentDeleteResponse(BaseModel):
    deleted: bool
    id: str


class DocumentSearchRequest(BaseModel):
    query: str = Field(min_length=2, max_length=4096)
    collection: str | None = Field(default=None, max_length=64)
    top_k: int = Field(default=5, ge=1, le=10)


class DocumentChunkResult(BaseModel):
    document_id: str
    filename: str
    collection: str
    chunk_index: int
    content: str
    score: float


class DocumentSearchResponse(BaseModel):
    results: list[DocumentChunkResult]
    semantic_model_loaded: bool


class RAGStatusResponse(BaseModel):
    document_count: int
    chunk_count: int
    vector_count: int
    semantic_model_loaded: bool
    lexical_search: bool


class MemoryFact(BaseModel):
    id: str
    key: str
    value: str
    source: str | None = None
    created_at: str
    updated_at: str


class MemoryFactListResponse(BaseModel):
    facts: list[MemoryFact]


class MemoryFactRequest(BaseModel):
    key: str = Field(min_length=1, max_length=80)
    value: str = Field(min_length=1, max_length=1000)


class MemoryFactDeleteResponse(BaseModel):
    deleted: bool
    id: str


class ChatMessage(BaseModel):
    role: str = Field(pattern="^(user|assistant|system)$")
    content: str


class ChatRequest(BaseModel):
    messages: list[ChatMessage] = Field(min_length=1)
    model: str | None = None
    chat_id: str | None = None
    request_id: str | None = Field(default=None, max_length=128)
    edit_from_message_id: str | None = None
    max_tokens: int = Field(default=1024, ge=1, le=8192)
    web_search: bool = False
    use_knowledge_base: bool = False
    use_memory: bool = False


class ChatStopRequest(BaseModel):
    request_id: str = Field(min_length=1, max_length=128)


class ChatUpdate(BaseModel):
    title: str = Field(min_length=1, max_length=120)


class ChatRegenerateRequest(BaseModel):
    chat_id: str
    model: str | None = None
    max_tokens: int = Field(default=1024, ge=1, le=8192)
    web_search: bool = False
    use_knowledge_base: bool = False
    use_memory: bool = False


class MessageResponse(BaseModel):
    id: str
    chat_id: str
    role: str
    content: str
    provider: str | None = None
    model: str | None = None
    tokens_in: int | None = None
    tokens_out: int | None = None
    latency_ms: int | None = None
    created_at: str
    sources: list[SearchResult] = Field(default_factory=list)


class ChatSummary(BaseModel):
    id: str
    title: str
    created_at: str
    updated_at: str


class ChatListResponse(BaseModel):
    chats: list[ChatSummary]


class ChatDetail(ChatSummary):
    messages: list[MessageResponse]


class ChatDeleteResponse(BaseModel):
    deleted: bool
    id: str


class ChatUsage(BaseModel):
    tokens_in: int
    tokens_out: int
    latency_ms: int
    provider: str
    model: str


class ChatResponse(BaseModel):
    chat_id: str
    message_id: str
    content: str
    provider: str
    model: str
    tokens_in: int
    tokens_out: int
    latency_ms: int
    sources: list[SearchResult] = Field(default_factory=list)
    search_warning: str | None = None
    knowledge_warning: str | None = None


class ProviderModels(BaseModel):
    provider: str
    models: list[str]
    configured: bool


class ModelsResponse(BaseModel):
    providers: list[ProviderModels]


class ProviderHealth(BaseModel):
    provider: str
    status: str
    configured: bool
    last_error: str | None = None
    degraded_at: str | None = None
    updated_at: str | None = None


class ProviderHealthResponse(BaseModel):
    providers: list[ProviderHealth]


class SettingsUpdate(BaseModel):
    google_api_key: str | None = None
    groq_api_key: str | None = None
    arena_api_key: str | None = None
    openrouter_api_key: str | None = None
    custom_api_key: str | None = None
    arena_base_url: str | None = Field(default=None, max_length=500)
    arena_bridge_path: str | None = Field(default=None, max_length=1000)
    ollama_base_url: str | None = Field(default=None, max_length=500)
    custom_base_url: str | None = Field(default=None, max_length=500)
    custom_model: str | None = Field(default=None, max_length=200)
    searxng_url: str | None = Field(default=None, max_length=500)


class SecretState(BaseModel):
    is_set: bool


class SettingsResponse(BaseModel):
    google_api_key: SecretState
    groq_api_key: SecretState
    arena_api_key: SecretState
    openrouter_api_key: SecretState
    custom_api_key: SecretState
    arena_base_url: str
    arena_bridge_path: str
    ollama_base_url: str
    custom_base_url: str
    custom_model: str
    searxng_url: str
    arena_bridge_installed: bool
    arena_bridge_running: bool
    local_model_present: bool
    keyring_available: bool


class ProviderRetryResponse(BaseModel):
    provider: str
    status: str
    configured: bool
    last_error: str | None = None


class LocalModelStatus(BaseModel):
    installed: bool
    path: str
    size_bytes: int | None = None
    engine_available: bool = False
    gpu_offload_available: bool = False
    active_gpu_layers: int = 0
    runtime: str = "llama.cpp is not installed"


class LocalModelSearchRequest(BaseModel):
    query: str = Field(min_length=2, max_length=120)
    limit: int = Field(default=10, ge=1, le=20)


class LocalModelArtifact(BaseModel):
    id: str
    source: Literal["huggingface", "modelscope"]
    repository_id: str = Field(min_length=3, max_length=200)
    revision: str = Field(min_length=1, max_length=128)
    filename: str = Field(min_length=1, max_length=500)
    model_name: str = Field(min_length=1, max_length=300)
    size_bytes: int | None = Field(default=None, ge=0)
    sha256: str | None = Field(default=None, pattern=r"^[a-fA-F0-9]{64}$")
    downloads: int | None = Field(default=None, ge=0)
    likes: int | None = Field(default=None, ge=0)
    license: str | None = Field(default=None, max_length=80)


class LocalModelSourceIssue(BaseModel):
    source: Literal["huggingface", "modelscope"]
    error: str = Field(max_length=240)


class LocalModelSearchResponse(BaseModel):
    results: list[LocalModelArtifact]
    source_issues: list[LocalModelSourceIssue]


class LocalModelDownloadRequest(BaseModel):
    source: Literal["huggingface", "modelscope"]
    repository_id: str = Field(min_length=3, max_length=200)
    revision: str = Field(min_length=1, max_length=128)
    filename: str = Field(min_length=1, max_length=500)
