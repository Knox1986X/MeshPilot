"""Validated request and response models for the Phase 2 API."""

from pydantic import BaseModel, Field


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


class ChatStopRequest(BaseModel):
    request_id: str = Field(min_length=1, max_length=128)


class ChatUpdate(BaseModel):
    title: str = Field(min_length=1, max_length=120)


class ChatRegenerateRequest(BaseModel):
    chat_id: str
    model: str | None = None
    max_tokens: int = Field(default=1024, ge=1, le=8192)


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


class SecretState(BaseModel):
    is_set: bool


class SettingsResponse(BaseModel):
    google_api_key: SecretState
    groq_api_key: SecretState
