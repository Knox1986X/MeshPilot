const API_ROOT = '/api';

async function jsonRequest(path, options = {}) {
  const response = await fetch(`${API_ROOT}${path}`, {
    ...options,
    headers: { 'content-type': 'application/json', ...options.headers },
  });
  if (!response.ok) {
    let detail = `Request failed (${response.status})`;
    try {
      const body = await response.json();
      detail = body.detail || detail;
    } catch {
      // Keep the HTTP fallback message.
    }
    throw new Error(detail);
  }
  return response.json();
}

export function getSettings() {
  return jsonRequest('/settings');
}

export function updateSettings(values) {
  return jsonRequest('/settings', {
    method: 'PUT',
    body: JSON.stringify(values),
  });
}

export function getModels() {
  return jsonRequest('/models');
}

export function getProviderHealth() {
  return jsonRequest('/providers/health');
}

export function searchWeb(query, max_results = 5) {
  return jsonRequest('/search', { method: 'POST', body: JSON.stringify({ query, max_results }) });
}

export function getSearchHealth() {
  return jsonRequest('/search/health');
}

export function retryProvider(provider) {
  return jsonRequest(`/providers/${encodeURIComponent(provider)}/retry`, { method: 'POST' });
}

export function getLocalModelStatus() {
  return jsonRequest('/local/model/status');
}

export function getDocuments() {
  return jsonRequest('/files');
}

export function getRAGStatus() {
  return jsonRequest('/files/status');
}

export async function uploadDocument(file, collection = 'default') {
  const form = new FormData();
  form.append('file', file, file.name);
  form.append('collection', collection);
  const response = await fetch(`${API_ROOT}/files/upload`, { method: 'POST', body: form });
  if (!response.ok) {
    let detail = `Document upload failed (${response.status})`;
    try { detail = (await response.json()).detail || detail; } catch { /* use fallback */ }
    throw new Error(detail);
  }
  return response.json();
}

export function deleteDocument(id) {
  return jsonRequest(`/files/${encodeURIComponent(id)}`, { method: 'DELETE' });
}

export function getMemory() {
  return jsonRequest('/memory');
}

export function createMemory(key, value) {
  return jsonRequest('/memory', { method: 'POST', body: JSON.stringify({ key, value }) });
}

export function updateMemory(id, key, value) {
  return jsonRequest(`/memory/${encodeURIComponent(id)}`, { method: 'PUT', body: JSON.stringify({ key, value }) });
}

export function deleteMemory(id) {
  return jsonRequest(`/memory/${encodeURIComponent(id)}`, { method: 'DELETE' });
}

export async function searchLocalModels(query) {
  return jsonRequest('/local/models/search', {
    method: 'POST',
    body: JSON.stringify({ query, limit: 12 }),
  });
}

export async function downloadCatalogModel(artifact) {
  const response = await fetch(`${API_ROOT}/local/models/download`, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({
      source: artifact.source,
      repository_id: artifact.repository_id,
      revision: artifact.revision,
      filename: artifact.filename,
    }),
  });
  if (!response.ok) {
    let detail = `Model download failed (${response.status})`;
    try { detail = (await response.json()).detail || detail; } catch { /* use HTTP fallback */ }
    throw new Error(detail);
  }
  if (!response.body) throw new Error('Streaming response is unavailable in this browser');
  return response.body;
}

export async function downloadLocalModel() {
  const response = await fetch(`${API_ROOT}/local/model/download`, { method: 'POST' });
  if (!response.ok) {
    let detail = `Model download failed (${response.status})`;
    try { detail = (await response.json()).detail || detail; } catch { /* use fallback */ }
    throw new Error(detail);
  }
  if (!response.body) throw new Error('Streaming response is unavailable in this browser');
  return response.body;
}

export async function uploadLocalModel(file) {
  const form = new FormData();
  form.append('file', file, file.name);
  const response = await fetch(`${API_ROOT}/local/model/upload`, { method: 'POST', body: form });
  if (!response.ok) {
    let detail = `Model upload failed (${response.status})`;
    try { detail = (await response.json()).detail || detail; } catch { /* use fallback */ }
    throw new Error(detail);
  }
  if (!response.body) throw new Error('Streaming response is unavailable in this browser');
  return response.body;
}

export function listChats() {
  return jsonRequest('/chats');
}

export function createChat() {
  return jsonRequest('/chats', { method: 'POST' });
}

export function getChat(id) {
  return jsonRequest(`/chats/${encodeURIComponent(id)}`);
}

export function updateChat(id, values) {
  return jsonRequest(`/chats/${encodeURIComponent(id)}`, {
    method: 'PUT',
    body: JSON.stringify(values),
  });
}

export function deleteChat(id) {
  return jsonRequest(`/chats/${encodeURIComponent(id)}`, { method: 'DELETE' });
}

export function regenerateChat(chat_id, model, web_search = false, use_knowledge_base = false, use_memory = false) {
  return jsonRequest('/chat/regenerate', {
    method: 'POST',
    body: JSON.stringify({ chat_id, model: model || null, web_search, use_knowledge_base, use_memory }),
  });
}

export function stopChat(request_id) {
  return jsonRequest('/chat/stop', {
    method: 'POST',
    body: JSON.stringify({ request_id }),
  });
}

export async function streamChat(messages, options = {}) {
  const { signal, ...payloadOptions } = options;
  const response = await fetch(`${API_ROOT}/chat/stream`, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ messages, ...payloadOptions }),
    signal,
  });
  if (!response.ok) {
    let detail = `Chat request failed (${response.status})`;
    try {
      detail = (await response.json()).detail || detail;
    } catch {
      // Keep the HTTP fallback message.
    }
    throw new Error(detail);
  }
  if (!response.body) throw new Error('Streaming response is not available in this browser');
  return response.body;
}
