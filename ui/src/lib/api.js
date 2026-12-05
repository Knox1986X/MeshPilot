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

export function regenerateChat(chat_id, model) {
  return jsonRequest('/chat/regenerate', {
    method: 'POST',
    body: JSON.stringify({ chat_id, model: model || null }),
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
