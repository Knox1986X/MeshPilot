<script>
  import { onMount, tick } from 'svelte';
  import {
    createChat,
    deleteChat as removeChat,
    getChat,
    getModels,
    getProviderHealth,
    getSettings,
    getSearchHealth,
    getLocalModelStatus,
    getDocuments,
    getRAGStatus,
    getMemory,
    createMemory,
    updateMemory,
    deleteMemory,
    uploadDocument as uploadDocumentRequest,
    deleteDocument as deleteDocumentRequest,
    downloadLocalModel,
    downloadCatalogModel,
    searchLocalModels,
    uploadLocalModel,
    retryProvider as retryProviderRequest,
    listChats,
    regenerateChat,
    stopChat,
    streamChat,
    updateSettings,
  } from '../lib/api.js';
  import { readEventStream } from '../lib/streaming.js';
  import { renderMarkdown } from '../lib/markdown.js';

  let activeTab = $state('chat');
  let modelSourceFilter = $state('all');
  let messages = $state([]);
  let chats = $state([]);
  let chatId = $state(null);
  let chatTitle = $state('New conversation');
  let draft = $state('');
  let sending = $state(false);
  let regenerating = $state(false);
  let loadingChat = $state(false);
  let loadingChats = $state(false);
  let errorMessage = $state('');
  let notice = $state('');
  let providerModels = $state([]);
  let providerHealth = $state([]);
  let selectedModel = $state('');
  let modelPickerOpen = $state(false);
  let activeModelIndex = $state(0);
  let modelPickerRoot = $state(null);
  let webSearchEnabled = $state(false);
  let searchHealth = $state({ configured: false, healthy: false, error: 'Search is not configured.' });
  let settings = $state({ google_api_key: { is_set: false }, groq_api_key: { is_set: false } });
  let secretInputs = $state({ google_api_key: '', groq_api_key: '', arena_api_key: '', openrouter_api_key: '', custom_api_key: '' });
  let endpointInputs = $state({ arena_base_url: '', arena_bridge_path: '', ollama_base_url: '', custom_base_url: '', custom_model: '', searxng_url: '' });
  let savingSecret = $state('');
  let savingEndpoints = $state(false);
  let localModel = $state({ installed: false, path: '', size_bytes: null, engine_available: false, gpu_offload_available: false, active_gpu_layers: 0, runtime: 'Checking local runtime…' });
  let documents = $state([]);
  let ragStatus = $state({ document_count: 0, chunk_count: 0, vector_count: 0, semantic_model_loaded: false, lexical_search: true });
  let documentCollection = $state('default');
  let uploadingDocument = $state(false);
  let useKnowledgeBase = $state(false);
  let useMemory = $state(false);
  let memoryFacts = $state([]);
  let memoryKey = $state('');
  let memoryValue = $state('');
  let editingMemoryId = $state(null);
  let savingMemory = $state(false);
  let downloadingModel = $state(false);
  let downloadProgress = $state(null);
  let modelSearchQuery = $state('');
  let modelSearchResults = $state([]);
  let modelSearchIssues = $state([]);
  let searchingModels = $state(false);
  let retryingProvider = $state('');
  let editingIndex = $state(null);
  let activeRequestId = $state(null);
  let bottomAnchor = $state(null);
  let composer = $state(null);

  let configuredModels = $derived(providerModels
    .filter((provider) => provider.configured)
    .flatMap((provider) => provider.models.map((model) => ({
      value: `${provider.provider}:${model}`,
      provider: provider.provider,
      model,
    }))));
  let visibleModelResults = $derived(modelSourceFilter === 'all'
    ? modelSearchResults
    : modelSearchResults.filter((artifact) => artifact.source === modelSourceFilter));
  let installedLocalModel = $derived(providerModels.find((provider) => provider.provider === 'local')?.models?.[0] || 'No model selected');
  let selectedModelItem = $derived(configuredModels.find((item) => item.value === selectedModel) || null);

  onMount(() => {
    refreshSettings();
    refreshProviders();
    refreshDocuments();
    refreshMemory();
    refreshChats();
    routeFromLocation(true);
    window.addEventListener('keydown', onShortcut);
    window.addEventListener('pointerdown', onModelPickerOutsidePointer);
    window.addEventListener('popstate', onPopState);
    return () => {
      window.removeEventListener('keydown', onShortcut);
      window.removeEventListener('pointerdown', onModelPickerOutsidePointer);
      window.removeEventListener('popstate', onPopState);
    };
  });

  async function refreshSettings() {
    try {
      settings = await getSettings();
      endpointInputs = {
        arena_base_url: settings.arena_base_url || '',
        arena_bridge_path: settings.arena_bridge_path || '',
        ollama_base_url: settings.ollama_base_url || '',
        custom_base_url: settings.custom_base_url || '',
        custom_model: settings.custom_model || '',
        searxng_url: settings.searxng_url || '',
      };
      localModel = await getLocalModelStatus();
      searchHealth = await getSearchHealth();
    } catch (error) {
      errorMessage = error.message;
    }
  }

  async function refreshProviders() {
    try {
      const [models, health] = await Promise.all([getModels(), getProviderHealth()]);
      providerModels = models.providers;
      providerHealth = health.providers;
      const saved = localStorage.getItem('meshpilot:model');
      if (saved && configuredModels.some((item) => item.value === saved)) {
        selectedModel = saved;
      } else {
        selectedModel = configuredModels[0]?.value || '';
        if (selectedModel) localStorage.setItem('meshpilot:model', selectedModel);
      }
    } catch (error) {
      errorMessage = error.message;
    }
  }

  async function refreshSearchHealth() {
    try {
      searchHealth = await getSearchHealth();
    } catch (error) {
      searchHealth = { configured: Boolean(settings.searxng_url), healthy: false, error: error.message };
    }
  }

  async function refreshDocuments() {
    try {
      const [listed, status] = await Promise.all([getDocuments(), getRAGStatus()]);
      documents = listed.documents;
      ragStatus = status;
      if (!documents.length) useKnowledgeBase = false;
    } catch (error) {
      errorMessage = error.message;
    }
  }

  async function refreshMemory() {
    try {
      memoryFacts = (await getMemory()).facts;
      if (!memoryFacts.length) useMemory = false;
    } catch (error) {
      errorMessage = error.message;
    }
  }

  async function saveMemoryFact() {
    savingMemory = true;
    errorMessage = '';
    try {
      if (editingMemoryId) await updateMemory(editingMemoryId, memoryKey, memoryValue);
      else await createMemory(memoryKey, memoryValue);
      memoryKey = '';
      memoryValue = '';
      editingMemoryId = null;
      await refreshMemory();
      notice = 'Saved local memory.';
    } catch (error) {
      errorMessage = error.message;
    } finally {
      savingMemory = false;
    }
  }

  function editMemoryFact(fact) {
    editingMemoryId = fact.id;
    memoryKey = fact.key;
    memoryValue = fact.value;
  }

  async function removeMemoryFact(id) {
    try {
      await deleteMemory(id);
      if (editingMemoryId === id) {
        editingMemoryId = null;
        memoryKey = '';
        memoryValue = '';
      }
      await refreshMemory();
    } catch (error) {
      errorMessage = error.message;
    }
  }

  async function refreshChats() {
    loadingChats = true;
    try {
      chats = (await listChats()).chats;
      const current = chats.find((item) => item.id === chatId);
      if (current) chatTitle = current.title;
    } catch (error) {
      errorMessage = error.message;
    } finally {
      loadingChats = false;
    }
  }

  function navigate(path) {
    if (window.location.pathname !== path) history.pushState({}, '', path);
    routeFromLocation(true);
  }

  function onPopState() {
    routeFromLocation(true);
  }

  async function routeFromLocation(force = false) {
    let path = window.location.pathname;
    if (path === '/') {
      history.replaceState({}, '', '/chat/new');
      path = '/chat/new';
    }
    if (path === '/settings') {
      activeTab = 'settings';
      return;
    }
    if (path === '/models') {
      activeTab = 'models';
      return;
    }
    activeTab = 'chat';
    const match = path.match(/^\/chat\/([^/]+)\/?$/);
    const routeId = match ? decodeURIComponent(match[1]) : 'new';
    if (routeId === 'new') {
      if (force || chatId !== null) {
        chatId = null;
        chatTitle = 'New conversation';
        messages = [];
        editingIndex = null;
        errorMessage = '';
      }
      return;
    }
    if (!force && chatId === routeId) return;
    await loadChat(routeId);
  }

  async function loadChat(id) {
    loadingChat = true;
    errorMessage = '';
    try {
      const chat = await getChat(id);
      chatId = chat.id;
      chatTitle = chat.title;
      messages = chat.messages;
      editingIndex = null;
    } catch (error) {
      errorMessage = error.message;
      chatId = null;
      chatTitle = 'New conversation';
      messages = [];
      history.replaceState({}, '', '/chat/new');
    } finally {
      loadingChat = false;
    }
  }

  function onShortcut(event) {
    if (!(event.ctrlKey || event.metaKey)) return;
    if (event.key.toLowerCase() === 'k') {
      event.preventDefault();
      newChat();
    } else if (event.key === '/') {
      event.preventDefault();
      if (activeTab !== 'chat') navigate('/chat/new');
      tick().then(() => composer?.focus());
    }
  }

  function changeModel(value) {
    selectedModel = value;
    if (value) localStorage.setItem('meshpilot:model', value);
    else localStorage.removeItem('meshpilot:model');
  }

  function openModelPicker() {
    if (!configuredModels.length) return;
    const selectedIndex = configuredModels.findIndex((item) => item.value === selectedModel);
    activeModelIndex = selectedIndex >= 0 ? selectedIndex : 0;
    modelPickerOpen = true;
  }

  function toggleModelPicker() {
    if (modelPickerOpen) modelPickerOpen = false;
    else openModelPicker();
  }

  function chooseModel(item) {
    if (!item) return;
    changeModel(item.value);
    modelPickerOpen = false;
  }

  function onModelPickerKeydown(event) {
    const count = configuredModels.length;
    if (!count) return;
    if (event.key === 'ArrowDown') {
      event.preventDefault();
      if (!modelPickerOpen) openModelPicker();
      else activeModelIndex = (activeModelIndex + 1) % count;
    } else if (event.key === 'ArrowUp') {
      event.preventDefault();
      if (!modelPickerOpen) openModelPicker();
      else activeModelIndex = (activeModelIndex - 1 + count) % count;
    } else if (event.key === 'Home' && modelPickerOpen) {
      event.preventDefault();
      activeModelIndex = 0;
    } else if (event.key === 'End' && modelPickerOpen) {
      event.preventDefault();
      activeModelIndex = count - 1;
    } else if ((event.key === 'Enter' || event.key === ' ') && modelPickerOpen) {
      event.preventDefault();
      chooseModel(configuredModels[activeModelIndex]);
    } else if ((event.key === 'Escape' || event.key === 'Tab') && modelPickerOpen) {
      if (event.key === 'Escape') event.preventDefault();
      modelPickerOpen = false;
    }
  }

  function onModelPickerOutsidePointer(event) {
    if (modelPickerRoot && !modelPickerRoot.contains(event.target)) modelPickerOpen = false;
  }

  function newChat() {
    navigate('/chat/new');
    activeTab = 'chat';
    tick().then(() => composer?.focus());
  }

  function openChat(id) {
    navigate(`/chat/${encodeURIComponent(id)}`);
  }

  async function deleteChat(event, id) {
    event.stopPropagation();
    try {
      await removeChat(id);
      if (chatId === id) newChat();
      await refreshChats();
    } catch (error) {
      errorMessage = error.message;
    }
  }

  function editMessage(index) {
    const message = messages[index];
    if (!message?.id || message.role !== 'user' || sending) return;
    editingIndex = index;
    draft = message.content;
    notice = 'Editing this message will remove the following conversation turns.';
    tick().then(() => composer?.focus());
  }

  async function sendMessage() {
    const content = draft.trim();
    if (!content || sending) return;
    errorMessage = '';
    notice = '';
    const editingMessage = editingIndex !== null ? messages[editingIndex] : null;
    const historyBeforeEdit = editingIndex !== null
      ? messages.slice(0, editingIndex)
      : messages.filter((message) => message.role !== 'assistant' || message.content);

    try {
      if (!chatId) {
        const created = await createChat();
        chatId = created.id;
        chatTitle = created.title;
        history.pushState({}, '', `/chat/${encodeURIComponent(chatId)}`);
        await refreshChats();
      }

      const outgoing = [...historyBeforeEdit, { role: 'user', content }];
      messages = [...outgoing, { role: 'assistant', content: '', provider: '', model: '' }];
      const assistantIndex = messages.length - 1;
      const userIndex = assistantIndex - 1;
      const requestId = crypto.randomUUID ? crypto.randomUUID() : `${Date.now()}-${Math.random()}`;
      activeRequestId = requestId;
      sending = true;
      draft = '';
      editingIndex = null;

      const stream = await streamChat(outgoing, {
        chat_id: chatId,
        request_id: requestId,
        model: selectedModel || null,
        web_search: webSearchEnabled,
        use_knowledge_base: useKnowledgeBase,
        use_memory: useMemory,
        edit_from_message_id: editingMessage?.id || null,
      });
      await readEventStream(stream, (event) => {
        if (event.type === 'user_saved') {
          messages[userIndex].id = event.message.id;
        } else if (event.type === 'token') {
          messages[assistantIndex].content += event.content;
        } else if (event.type === 'sources') {
          messages[assistantIndex].sources = event.results || [];
          notice = event.results?.length ? `Found ${event.results.length} web sources.` : 'No web search results found.';
        } else if (event.type === 'documents') {
          messages[assistantIndex].sources = [...(messages[assistantIndex].sources || []), ...(event.results || [])];
          if (event.results?.length) notice = `Found ${event.results.length} document excerpts.`;
        } else if (event.type === 'memory') {
          notice = `Applied ${event.count} saved memory fact${event.count === 1 ? '' : 's'}.`;
        } else if (event.type === 'knowledge_error') {
          notice = `Document search unavailable: ${event.message}`;
        } else if (event.type === 'search_error') {
          notice = `Web search unavailable: ${event.message}`;
        } else if (event.type === 'error') {
          if (event.reset) messages[assistantIndex].content = '';
          notice = event.message;
          if (event.final) errorMessage = event.message;
        } else if (event.type === 'done') {
          messages[assistantIndex].provider = event.usage.provider;
          messages[assistantIndex].model = event.usage.model;
          messages[assistantIndex].id = event.message_id || '';
          notice = event.cancelled ? 'Generation stopped.' : '';
        }
        tick().then(() => bottomAnchor?.scrollIntoView({ behavior: 'smooth', block: 'end' }));
      });
      await refreshChats();
    } catch (error) {
      errorMessage = error.message;
    } finally {
      sending = false;
      activeRequestId = null;
      if (errorMessage) {
        const generationError = errorMessage;
        await refreshProviders();
        errorMessage = generationError;
      }
      await tick();
      composer?.focus();
    }
  }

  async function stopGeneration() {
    if (!activeRequestId) return;
    try {
      await stopChat(activeRequestId);
      notice = 'Stopping generation…';
    } catch (error) {
      errorMessage = error.message;
    }
  }

  async function regenerateLast() {
    if (!chatId || regenerating || sending) return;
    const lastIndex = messages.length - 1;
    const lastMessage = messages[lastIndex];
    if (!lastMessage || lastMessage.role !== 'assistant') return;
    const previousContent = lastMessage.content;
    errorMessage = '';
    regenerating = true;
    messages[lastIndex].content = '';
    try {
      const response = await regenerateChat(chatId, selectedModel, webSearchEnabled, useKnowledgeBase, useMemory);
      messages[lastIndex] = { ...messages[lastIndex], ...response };
      notice = response.search_warning || response.knowledge_warning || '';
      await refreshChats();
    } catch (error) {
      messages[lastIndex].content = previousContent;
      errorMessage = error.message;
    } finally {
      regenerating = false;
    }
  }

  async function copyCode(event) {
    const target = event.target instanceof Element ? event.target : null;
    const button = target?.closest('.copy-code-button');
    if (!button) return;
    const text = button.parentElement?.querySelector('code')?.innerText;
    if (!text) return;
    try {
      await navigator.clipboard.writeText(text);
      notice = 'Code copied to clipboard.';
    } catch {
      errorMessage = 'Clipboard access is unavailable in this browser.';
    }
  }

  const keyProviders = [
    { field: 'arena_api_key', name: 'Arena bridge', priority: '1 · LMArenaBridge', optional: true },
    { field: 'google_api_key', name: 'Google AI Studio', priority: '2 · Gemini API', optional: false },
    { field: 'groq_api_key', name: 'Groq', priority: '3 · API', optional: false },
    { field: 'openrouter_api_key', name: 'OpenRouter', priority: '4 · free models only', optional: true },
    { field: 'custom_api_key', name: 'Custom endpoint', priority: 'Optional', optional: true },
  ];

  async function saveKey(field) {
    savingSecret = field;
    errorMessage = '';
    try {
      settings = await updateSettings({ [field]: secretInputs[field] });
      secretInputs[field] = '';
      const label = keyProviders.find((provider) => provider.field === field)?.name || field;
      notice = `${label} key saved to the OS keyring.`;
      await refreshProviders();
    } catch (error) {
      errorMessage = error.message;
    } finally {
      savingSecret = '';
    }
  }

  async function clearKey(field) {
    try {
      settings = await updateSettings({ [field]: '' });
      notice = 'Key removed from the OS keyring.';
      await refreshProviders();
    } catch (error) {
      errorMessage = error.message;
    }
  }

  async function saveProviderSettings() {
    savingEndpoints = true;
    errorMessage = '';
    try {
      settings = await updateSettings(endpointInputs);
      searchHealth = await getSearchHealth();
      notice = 'Provider endpoints saved.';
      await refreshProviders();
    } catch (error) {
      errorMessage = error.message;
    } finally {
      savingEndpoints = false;
    }
  }

  async function retryOneProvider(name) {
    retryingProvider = name;
    try {
      const result = await retryProviderRequest(name);
      providerHealth = providerHealth.map((item) => item.provider === name ? { ...item, ...result } : item);
      notice = `${name} health check: ${result.status}.`;
      await refreshProviders();
    } catch (error) {
      errorMessage = error.message;
    } finally {
      retryingProvider = '';
    }
  }

  async function uploadDocument(event) {
    const input = event.currentTarget;
    const file = input.files?.[0];
    if (!file) return;
    uploadingDocument = true;
    errorMessage = '';
    try {
      const indexed = await uploadDocumentRequest(file, documentCollection.trim() || 'default');
      notice = `Indexed ${indexed.filename}: ${indexed.chunk_count} chunks${indexed.semantic_indexed ? ' with local CPU embeddings' : ' with BM25 (no cached embedding model)'}.`;
      await refreshDocuments();
    } catch (error) {
      errorMessage = error.message;
    } finally {
      uploadingDocument = false;
      input.value = '';
    }
  }

  async function removeDocument(id) {
    try {
      await deleteDocumentRequest(id);
      documents = documents.filter((document) => document.id !== id);
      await refreshDocuments();
      notice = 'Document and its index deleted.';
    } catch (error) {
      errorMessage = error.message;
    }
  }

  async function consumeModelProgress(stream, successMessage) {
    await readEventStream(stream, (event) => {
      downloadProgress = event;
      if (event.type === 'error') errorMessage = event.message;
      if (event.type === 'done') {
        notice = successMessage;
        localModel = { ...localModel, installed: true, path: event.path, size_bytes: event.downloaded_bytes };
      }
    });
  }

  async function downloadModel() {
    downloadingModel = true;
    downloadProgress = { type: 'progress', percent: 0, downloaded_bytes: 0 };
    errorMessage = '';
    try {
      await consumeModelProgress(await downloadLocalModel(), 'Local Qwen3 model downloaded and ready.');
    } catch (error) {
      errorMessage = error.message;
    } finally {
      downloadingModel = false;
      await refreshProviders();
    }
  }

  async function searchModels() {
    const query = modelSearchQuery.trim();
    if (query.length < 2 || searchingModels) return;
    searchingModels = true;
    modelSearchIssues = [];
    errorMessage = '';
    try {
      const response = await searchLocalModels(query);
      modelSearchResults = response.results;
      modelSearchIssues = response.source_issues;
      if (!response.results.length) notice = 'No GGUF files found on the connected model hubs.';
    } catch (error) {
      errorMessage = error.message;
    } finally {
      searchingModels = false;
    }
  }

  async function downloadCatalogArtifact(artifact) {
    if (!artifact.sha256 || downloadingModel) return;
    downloadingModel = true;
    downloadProgress = { type: 'progress', percent: 0, downloaded_bytes: 0 };
    errorMessage = '';
    try {
      await consumeModelProgress(
        await downloadCatalogModel(artifact),
        `Installed ${artifact.model_name} as the active local model.`,
      );
      localModel = await getLocalModelStatus();
      await refreshProviders();
      const localModelId = `local:${artifact.repository_id}/${artifact.filename.split('/').pop()}`;
      if (configuredModels.some((item) => item.value === localModelId)) changeModel(localModelId);
    } catch (error) {
      errorMessage = error.message;
    } finally {
      downloadingModel = false;
    }
  }

  function modelQuantization(filename = '') {
    const match = filename.match(/(?:^|[-_.])(IQ\d_[A-Z0-9]+|Q\d_K_[A-Z_M]+|Q\d_[A-Z0-9]+|F16|F32|BF16)(?=[-_.]|$)/i);
    return match ? match[1].toUpperCase() : 'GGUF';
  }

  function formatModelSize(size) {
    if (!Number.isFinite(size) || size < 0) return 'Size unavailable';
    const units = ['B', 'KB', 'MB', 'GB', 'TB'];
    let value = size;
    let unit = 0;
    while (value >= 1024 && unit < units.length - 1) {
      value /= 1024;
      unit += 1;
    }
    return `${value.toFixed(unit === 0 ? 0 : 1)} ${units[unit]}`;
  }

  async function uploadModel(event) {
    const input = event.currentTarget;
    const file = input.files?.[0];
    if (!file) return;
    downloadingModel = true;
    downloadProgress = { type: 'progress', percent: 0, downloaded_bytes: 0 };
    errorMessage = '';
    try {
      await consumeModelProgress(await uploadLocalModel(file), 'Uploaded GGUF model is ready.');
    } catch (error) {
      errorMessage = error.message;
    } finally {
      downloadingModel = false;
      input.value = '';
      await refreshProviders();
    }
  }
</script>

<svelte:head>
  <title>MeshPilot</title>
  <meta name="description" content="Private, multi-provider AI chat running locally." />
</svelte:head>

<div class="app-shell flex min-h-screen text-slate-100">
  <aside class="app-sidebar flex w-64 shrink-0 flex-col border-r border-white/5 px-4 py-5 max-[760px]:w-[76px] max-[760px]:px-3">
    <button onclick={newChat} class="flex items-center gap-3 px-2 text-left">
      <div class="brand-mark grid h-10 w-10 shrink-0 place-items-center rounded-xl bg-cyan-400/10 ring-1 ring-cyan-300/25">
        <span class="brand-orb h-3.5 w-3.5 rounded-full bg-cyan-300 shadow-[0_0_20px_rgba(184,238,89,0.65)]"></span>
      </div>
      <span class="text-sm font-bold tracking-[0.15em] text-cyan-100 max-[760px]:hidden">MESHPILOT</span>
    </button>

    <button onclick={newChat} class="mt-8 flex items-center gap-3 rounded-xl bg-cyan-300 px-3.5 py-3 text-sm font-semibold text-slate-950 transition hover:bg-cyan-200 max-[760px]:justify-center max-[760px]:px-2" aria-label="New chat">
      <span class="text-xl leading-none">+</span><span class="max-[760px]:hidden">New chat</span>
    </button>

    <nav class="mt-5 space-y-1" aria-label="Main navigation">
      <button onclick={() => navigate('/chat/new')} class:nav-active={activeTab === 'chat'} class="nav-item" aria-current={activeTab === 'chat' ? 'page' : undefined}>
        <span class="text-lg">◌</span><span class="max-[760px]:hidden">Chat</span>
      </button>
      <button onclick={() => navigate('/models')} class:nav-active={activeTab === 'models'} class="nav-item" aria-current={activeTab === 'models' ? 'page' : undefined}>
        <span class="text-lg">▦</span><span class="max-[760px]:hidden">Model library</span>
      </button>
      <button onclick={() => navigate('/settings')} class:nav-active={activeTab === 'settings'} class="nav-item" aria-current={activeTab === 'settings' ? 'page' : undefined}>
        <span class="text-lg">⚙</span><span class="max-[760px]:hidden">Settings</span>
      </button>
    </nav>

    <section class="mt-6 flex min-h-0 flex-1 flex-col max-[760px]:hidden" aria-label="Chat history">
      <div class="mb-2 flex items-center justify-between px-2">
        <p class="text-[10px] font-semibold uppercase tracking-[0.18em] text-slate-600">Recent chats</p>
        {#if loadingChats}<span class="text-[10px] text-slate-600">Loading</span>{/if}
      </div>
      <div class="min-h-0 flex-1 space-y-1 overflow-y-auto">
        {#each chats as chat (chat.id)}
          <div class="group flex items-center gap-1 rounded-lg" class:chat-selected={chat.id === chatId}>
            <button onclick={() => openChat(chat.id)} title={chat.title} class="min-w-0 flex-1 truncate rounded-lg px-2.5 py-2 text-left text-xs text-slate-400 transition hover:text-slate-100">{chat.title}</button>
            <button onclick={(event) => deleteChat(event, chat.id)} class="mr-1 hidden rounded px-1.5 py-1 text-xs text-slate-600 hover:bg-rose-400/10 hover:text-rose-300 group-hover:block" aria-label={`Delete ${chat.title}`}>×</button>
          </div>
        {/each}
        {#if !loadingChats && chats.length === 0}
          <p class="px-2 py-2 text-xs text-slate-700">No conversations yet.</p>
        {/if}
      </div>
    </section>

    <div class="mt-5 border-t border-white/5 px-2 pt-4 max-[760px]:hidden">
      <p class="text-[10px] font-semibold uppercase tracking-[0.18em] text-slate-600">Provider priority</p>
      <div class="mt-3 space-y-2">
        {#each ['arena', 'google', 'groq', 'openrouter', 'ollama', 'custom', 'local'] as provider}
          {@const state = providerHealth.find((item) => item.provider === provider)}
          <div class="flex items-center gap-2 text-xs text-slate-400">
            <span class="h-1.5 w-1.5 rounded-full" class:bg-emerald-400={state?.status === 'ok'} class:bg-amber-400={state?.status === 'degraded'} class:bg-slate-600={!state || state.status === 'down'}></span>
            <span class="capitalize">{provider === 'google' ? 'Google AI Studio' : provider}</span>
          </div>
        {/each}
      </div>
      <p class="mt-5 text-[10px] font-medium tracking-[0.08em] text-slate-600">LOCAL-FIRST · AI ROUTING</p>
    </div>
  </aside>

  <main class="app-main flex min-w-0 flex-1 flex-col">
    <header class="app-topbar flex min-h-[72px] items-center justify-between gap-4 border-b border-white/5 px-7 py-3 max-[760px]:px-4">
      <div class="min-w-0">
        <p class="truncate text-sm font-semibold text-slate-100">{activeTab === 'chat' ? chatTitle : activeTab === 'models' ? 'Model library' : 'Settings'}</p>
        <p class="mt-0.5 text-xs text-slate-500">{activeTab === 'chat' ? 'Conversation saved locally' : activeTab === 'models' ? 'Discover · verify · run locally' : 'Credentials stay on this device'}</p>
      </div>
      {#if activeTab === 'chat'}
        <div class="model-picker-label flex shrink-0 items-center gap-2 text-xs text-slate-500">
          <span class="max-[520px]:hidden">Model</span>
          <div class="model-picker" bind:this={modelPickerRoot}>
            <button
              type="button"
              class="model-picker-trigger"
              class:model-picker-trigger-open={modelPickerOpen}
              role="combobox"
              aria-label="Choose AI model"
              aria-haspopup="listbox"
              aria-expanded={modelPickerOpen}
              aria-controls="model-options-list"
              aria-activedescendant={modelPickerOpen ? `model-option-${activeModelIndex}` : undefined}
              disabled={!configuredModels.length}
              onclick={toggleModelPicker}
              onkeydown={onModelPickerKeydown}
            >
              <span class="model-provider-token" aria-hidden="true">{selectedModelItem?.provider?.slice(0, 2).toUpperCase() || 'AI'}</span>
              <span class="model-picker-value">{selectedModelItem ? `${selectedModelItem.provider} · ${selectedModelItem.model}` : configuredModels.length ? 'Choose a model' : 'Auto failover'}</span>
              <span class="model-picker-chevron" class:model-picker-chevron-open={modelPickerOpen} aria-hidden="true"></span>
            </button>
            {#if modelPickerOpen}
              <div id="model-options-list" class="model-picker-menu" role="listbox" aria-label="Available AI models">
                {#each configuredModels as item, index (item.value)}
                  <button
                    id={`model-option-${index}`}
                    type="button"
                    class="model-picker-option"
                    class:model-picker-option-active={activeModelIndex === index}
                    class:model-picker-option-selected={selectedModel === item.value}
                    role="option"
                    tabindex="-1"
                    aria-selected={selectedModel === item.value}
                    onmouseenter={() => activeModelIndex = index}
                    onclick={() => chooseModel(item)}
                  >
                    <span class="model-option-provider" aria-hidden="true">{item.provider.slice(0, 2).toUpperCase()}</span>
                    <span class="model-option-copy"><span class="model-option-vendor">{item.provider}</span><span class="model-option-name">{item.model}</span></span>
                    {#if selectedModel === item.value}<span class="model-option-check" aria-hidden="true">✓</span>{/if}
                  </button>
                {/each}
              </div>
            {/if}
          </div>
        </div>
      {/if}
    </header>

    {#if activeTab === 'chat'}
      <section class="chat-workspace flex min-h-0 flex-1 flex-col">
        <div class="chat-scroll flex-1 overflow-y-auto px-6 py-8 max-[760px]:px-4">
          <div class="mx-auto flex max-w-4xl flex-col gap-7">
            {#if loadingChat}
              <div class="my-auto flex min-h-[40vh] items-center justify-center text-sm text-slate-500">Loading conversation…</div>
            {:else if messages.length === 0}
              <div class="welcome-panel my-auto flex min-h-[45vh] flex-col items-center justify-center text-center">
                <div class="welcome-mark mb-5 grid h-16 w-16 place-items-center rounded-2xl border border-cyan-300/15 bg-cyan-300/5 text-xl font-black tracking-[0.14em] text-cyan-200">M</div>
                <p class="mb-3 text-[10px] font-semibold uppercase tracking-[0.24em] text-cyan-200/80">Private by design · your models, your rules</p>
                <h1 class="text-3xl font-semibold tracking-tight max-[520px]:text-2xl">Your AI workspace, without the noise.</h1>
                <p class="mt-3 max-w-lg text-sm leading-6 text-slate-500">Connect the providers you trust, keep your conversations on this device, and let MeshPilot route each request with a clear fallback path.</p>
                <button onclick={() => navigate('/settings')} class="welcome-action mt-7 rounded-lg border border-cyan-300/20 px-4 py-2.5 text-sm text-cyan-200 transition hover:bg-cyan-300/10">Configure providers <span aria-hidden="true">↗</span></button>
              </div>
            {/if}

            {#each messages as message, index (message.id || `pending-${index}`)}
              <article class="flex gap-3" class:justify-end={message.role === 'user'}>
                {#if message.role === 'assistant'}
                  <div class="mt-1 grid h-8 w-8 shrink-0 place-items-center rounded-lg bg-cyan-300/10 text-xs font-bold text-cyan-200">M</div>
                {/if}
                <div class="min-w-0 max-w-[88%]">
                  <div class="message-bubble" class:user-bubble={message.role === 'user'} class:assistant-bubble={message.role === 'assistant'}>
                    {#if message.role === 'assistant' && !message.content && (sending || regenerating)}
                      <div class="flex items-center gap-1.5 py-1" aria-label="Generating response">
                        <span class="typing-dot"></span><span class="typing-dot delay-1"></span><span class="typing-dot delay-2"></span>
                      </div>
                    {:else}
                      <div class="markdown-content" onclick={copyCode} role="presentation">{@html renderMarkdown(message.content)}</div>
                    {/if}
                  </div>
                  {#if message.role === 'assistant' && message.sources?.length}
                    <div class="mt-2 space-y-2 rounded-lg border border-white/5 bg-white/[0.02] p-3" aria-label="Web search sources">
                      <p class="text-[10px] font-semibold uppercase tracking-wider text-slate-500">Web sources</p>
                      {#each message.sources as source, sourceIndex (`${source.kind}-${source.url || source.document_id}-${sourceIndex}`)}
                        {#if source.kind === 'document'}
                          <div class="block rounded-md text-xs">
                            <span class="text-violet-200">Document · {source.title}</span>
                            {#if source.snippet}<span class="mt-1 block line-clamp-2 text-slate-500">{source.snippet}</span>{/if}
                          </div>
                        {:else}
                          <a href={source.url} target="_blank" rel="noopener noreferrer" class="block rounded-md text-xs hover:bg-white/[0.03]">
                            <span class="text-cyan-200">[{sourceIndex + 1}] {source.title}</span>
                            {#if source.snippet}<span class="mt-1 block line-clamp-2 text-slate-500">{source.snippet}</span>{/if}
                          </a>
                        {/if}
                      {/each}
                    </div>
                  {/if}
                  {#if message.role === 'user' && message.id && !sending}
                    <button onclick={() => editMessage(index)} class="mt-1 px-1 text-[11px] text-slate-600 hover:text-cyan-200">Edit and resend</button>
                  {/if}
                  {#if message.role === 'assistant' && message.provider}
                    <div class="mt-2 flex items-center gap-3 px-1">
                      <p class="text-[11px] text-slate-600">{message.provider} · {message.model}</p>
                      {#if index === messages.length - 1 && !sending}
                        <button onclick={regenerateLast} disabled={regenerating} class="text-[11px] text-slate-600 hover:text-cyan-200 disabled:opacity-40">{regenerating ? 'Regenerating…' : 'Regenerate'}</button>
                      {/if}
                    </div>
                  {/if}
                </div>
                {#if message.role === 'user'}
                  <div class="mt-1 grid h-8 w-8 shrink-0 place-items-center rounded-lg bg-slate-700/70 text-xs font-semibold text-slate-300">You</div>
                {/if}
              </article>
            {/each}
            <div bind:this={bottomAnchor}></div>
          </div>
        </div>

        <div class="composer-dock border-t border-white/5 px-6 pb-5 pt-4 max-[760px]:px-4">
          <div class="mx-auto max-w-4xl">
            {#if notice && !errorMessage}
              <p class="mb-2 text-xs text-amber-300/90" role="status">{notice}</p>
            {/if}
            {#if errorMessage}
              <p class="mb-2 rounded-lg border border-rose-400/15 bg-rose-400/5 px-3 py-2 text-xs text-rose-200" role="alert">{errorMessage}</p>
            {/if}
            {#if editingIndex !== null}
              <div class="mb-2 flex items-center justify-between text-xs text-amber-200/80">
                <span>Editing message — later turns will be removed when sent.</span>
                <button onclick={() => { editingIndex = null; draft = ''; notice = ''; }} class="text-slate-400 hover:text-white">Cancel</button>
              </div>
            {/if}
            <div class="composer-panel rounded-2xl border border-white/10 p-3 shadow-xl shadow-black/10 focus-within:border-cyan-300/30">
              <textarea
                bind:this={composer}
                bind:value={draft}
                onkeydown={(event) => { if ((event.ctrlKey || event.metaKey) && event.key === 'Enter') { event.preventDefault(); sendMessage(); } }}
                rows="2"
                placeholder="Message MeshPilot…"
                aria-label="Message MeshPilot"
                class="max-h-48 min-h-14 w-full resize-y bg-transparent px-2 py-1 text-sm leading-6 text-slate-100 outline-none placeholder:text-slate-600"
              ></textarea>
              <div class="flex items-center justify-between gap-3 px-1 pt-2">
                <div class="flex min-w-0 items-center gap-3">
                  <label class="flex shrink-0 items-center gap-1.5 text-[11px] text-slate-400" title={searchHealth.healthy ? 'Include SearXNG search results as untrusted user-turn context' : searchHealth.error || 'Configure SearXNG in Settings'}>
                    <input type="checkbox" bind:checked={webSearchEnabled} disabled={!searchHealth.configured} class="accent-cyan-300" />
                    Web search
                  </label>
                  <label class="flex shrink-0 items-center gap-1.5 text-[11px] text-slate-400" title="Use indexed local files as untrusted context for this turn">
                    <input type="checkbox" bind:checked={useKnowledgeBase} disabled={!documents.length} class="accent-violet-300" />
                    Documents {#if documents.length}<span class="text-slate-600">({documents.length})</span>{/if}
                  </label>
                  <label class="flex shrink-0 items-center gap-1.5 text-[11px] text-slate-400" title="Use relevant saved facts as untrusted context for this turn">
                    <input type="checkbox" bind:checked={useMemory} disabled={!memoryFacts.length} class="accent-emerald-300" />
                    Memory
                  </label>
                  <span class="truncate text-[11px] text-slate-600 max-[520px]:hidden">Ctrl + Enter to send · Ctrl + K for a new chat</span>
                </div>
                {#if sending}
                  <button onclick={stopGeneration} class="rounded-lg border border-rose-300/25 px-3.5 py-2 text-xs font-semibold text-rose-200 transition hover:bg-rose-300/10">Stop</button>
                {:else}
                  <button onclick={sendMessage} disabled={!draft.trim() || regenerating} class="flex items-center gap-2 rounded-lg bg-cyan-300 px-3.5 py-2 text-xs font-semibold text-slate-950 transition hover:bg-cyan-200 disabled:cursor-not-allowed disabled:opacity-40">Send <span aria-hidden="true">↗</span></button>
                {/if}
              </div>
            </div>
            <p class="mt-2 text-center text-[10px] text-slate-600">Your conversations are stored in the local SQLite database.</p>
          </div>
        </div>
      </section>
    {:else if activeTab === 'models'}
      <section class="model-library-scroll flex-1 overflow-y-auto px-7 py-8 max-[760px]:px-4">
        <div class="mx-auto max-w-6xl">
          <header class="library-hero mb-7">
            <div class="min-w-0">
              <p class="mb-3 text-[10px] font-bold uppercase tracking-[0.24em] text-cyan-200/75">MeshPilot · Local intelligence</p>
              <h1 class="text-3xl font-semibold tracking-tight max-[520px]:text-2xl">Find your next model.</h1>
              <p class="mt-3 max-w-2xl text-sm leading-6 text-slate-500">Search Hugging Face and ModelScope together. Compare quantized GGUF files, verify their published checksums, then install one model locally.</p>
            </div>
            <aside class="active-model-card">
              <span class="active-model-icon">M</span>
              <div class="min-w-0 flex-1">
                <p class="text-[10px] font-semibold uppercase tracking-[0.15em] text-slate-500">Active local slot</p>
                <p class="mt-1 truncate text-xs font-medium text-slate-200">{localModel.installed ? installedLocalModel : 'No model installed'}</p>
                <p class="mt-1 truncate text-[10px] text-slate-600">{localModel.installed ? `${formatModelSize(localModel.size_bytes)} · ${localModel.runtime}` : 'One model active · CUDA auto-offload when available'}</p>
              </div>
              <span class="model-live-dot" class:model-live={localModel.installed}></span>
            </aside>
          </header>

          <section class="library-search-panel">
            <form onsubmit={(event) => { event.preventDefault(); searchModels(); }} class="library-search-form">
              <span class="search-glyph" aria-hidden="true">⌕</span>
              <input bind:value={modelSearchQuery} maxlength="120" minlength="2" required class="library-search-input" aria-label="Search local GGUF models" placeholder="Search a model, family or task — for example Qwen 3 4B" />
              <button type="submit" disabled={searchingModels || modelSearchQuery.trim().length < 2} class="settings-button search-submit">{searchingModels ? 'Searching…' : 'Search hubs'} <span aria-hidden="true">↗</span></button>
            </form>
            <div class="library-toolbar">
              <div class="source-filters" role="group" aria-label="Filter model hub">
                {#each [{ id: 'all', label: 'All hubs' }, { id: 'huggingface', label: 'Hugging Face' }, { id: 'modelscope', label: 'ModelScope' }] as filter (filter.id)}
                  <button onclick={() => { modelSourceFilter = filter.id; }} class="source-filter" class:source-filter-active={modelSourceFilter === filter.id}>{filter.label}</button>
                {/each}
              </div>
              <p class="text-[11px] text-slate-600">{searchingModels ? 'Querying official hubs in parallel…' : `${visibleModelResults.length} GGUF ${visibleModelResults.length === 1 ? 'file' : 'files'}`}</p>
            </div>
          </section>

          {#if modelSearchIssues.length}
            <div class="hub-notices mt-4" role="status">
              {#each modelSearchIssues as issue (`${issue.source}:${issue.error}`)}
                <p><span class="font-semibold">{issue.source}</span> · {issue.error}</p>
              {/each}
            </div>
          {/if}

          {#if visibleModelResults.length}
            <div class="mt-5 grid grid-cols-1 gap-4 md:grid-cols-2 xl:grid-cols-3">
              {#each visibleModelResults as artifact (artifact.id)}
                {@const quant = modelQuantization(artifact.filename)}
                <article class="model-result-card">
                  <div class="model-cover" class:model-cover-hf={artifact.source === 'huggingface'} class:model-cover-ms={artifact.source === 'modelscope'}>
                    <div class="cover-orbit cover-orbit-one"></div><div class="cover-orbit cover-orbit-two"></div>
                    <div class="cover-topline"><span>{artifact.source === 'huggingface' ? 'HF HUB' : 'MODELSCOPE'}</span><span>GGUF</span></div>
                    <div class="cover-center"><span class="cover-monogram">{artifact.source === 'huggingface' ? 'HF' : 'MS'}</span><span class="cover-quant">{quant}</span></div>
                    <div class="cover-bottomline"><span>LOCAL MODEL CATALOG</span><span>{formatModelSize(artifact.size_bytes)}</span></div>
                  </div>
                  <div class="model-card-body">
                    <div class="flex items-start justify-between gap-3">
                      <div class="min-w-0">
                        <h2 class="model-card-title">{artifact.repository_id}</h2>
                        <p class="mt-1 truncate text-xs text-slate-500" title={artifact.filename}>{artifact.filename}</p>
                      </div>
                      <span class="quant-pill">{quant}</span>
                    </div>
                    <div class="model-card-metadata">
                      <span>{formatModelSize(artifact.size_bytes)}</span>
                      {#if artifact.license}<span>{artifact.license}</span>{/if}
                      {#if artifact.downloads !== null}<span>{artifact.downloads.toLocaleString()} pulls</span>{/if}
                    </div>
                    <p class="model-card-hash">SHA-256 · {artifact.sha256 ? artifact.sha256.slice(0, 16) : 'unavailable — install disabled'}</p>
                    <button onclick={() => downloadCatalogArtifact(artifact)} disabled={downloadingModel || !artifact.sha256 || !artifact.size_bytes || artifact.size_bytes > 256 * 1024 ** 3} title={!artifact.sha256 ? 'The hub did not publish a SHA-256 checksum' : !artifact.size_bytes || artifact.size_bytes > 256 * 1024 ** 3 ? 'File size metadata is missing or exceeds 256 GiB' : 'Verify, download and activate this model'} class="settings-button model-install-button">{downloadingModel ? 'Downloading & verifying…' : 'Download & use'} <span aria-hidden="true">↗</span></button>
                  </div>
                </article>
              {/each}
            </div>
          {:else if modelSearchResults.length}
            <div class="library-empty-state mt-5"><span class="empty-state-mark">⌕</span><h2>No files from this hub filter</h2><p>Choose another source or switch back to All hubs.</p></div>
          {:else}
            <div class="library-empty-state mt-5"><span class="empty-state-mark">M</span><h2>{modelSearchQuery ? 'No GGUF files found' : 'Your model shelf is ready'}</h2><p>{modelSearchQuery ? 'Try a broader model family name. MeshPilot checks both hubs independently.' : 'Search once to compare matching GGUF variants from both model hubs.'}</p><div class="quick-searches"><button onclick={() => { modelSearchQuery = 'Qwen'; searchModels(); }}>Qwen</button><button onclick={() => { modelSearchQuery = 'Llama'; searchModels(); }}>Llama</button><button onclick={() => { modelSearchQuery = 'Gemma'; searchModels(); }}>Gemma</button><button onclick={() => { modelSearchQuery = 'DeepSeek'; searchModels(); }}>DeepSeek</button></div></div>
          {/if}

          {#if downloadingModel}
            <div class="transfer-panel mt-5" role="status"><div class="flex items-center justify-between gap-3"><span class="text-xs font-semibold text-slate-200">Downloading · verifying · activating</span><span class="text-xs text-cyan-200">{downloadProgress?.percent ?? '…'}%</span></div><div class="transfer-track mt-3"><span style={`width:${downloadProgress?.percent ?? 0}%`}></span></div><p class="mt-2 text-[10px] text-slate-500">{formatModelSize(downloadProgress?.downloaded_bytes || 0)} / {formatModelSize(downloadProgress?.total_bytes)}</p></div>
          {/if}

          <section class="model-library-footer mt-6">
            <div class="min-w-0"><p class="text-xs font-semibold text-slate-200">Have a GGUF already?</p><p class="mt-1 text-[11px] leading-5 text-slate-500">Upload a file or use the pinned Qwen fallback. Installing a catalog model safely replaces the one active local slot.</p></div>
            <div class="flex flex-wrap gap-2">
              <button onclick={downloadModel} disabled={downloadingModel || localModel.installed} class="clear-button">{localModel.installed ? 'Pinned fallback ready' : 'Get pinned Qwen3'}</button>
              <label class="clear-button cursor-pointer">Upload GGUF<input type="file" accept=".gguf,application/octet-stream" onchange={uploadModel} disabled={downloadingModel || localModel.installed} class="sr-only" /></label>
              <button onclick={() => navigate('/settings')} class="clear-button">Provider settings</button>
            </div>
          </section>

          <p class="library-safety-note mt-4">Nothing downloads until you click. MeshPilot pins a hub revision, restricts transfers to official hub domains, and checks the published SHA-256, size and GGUF header. It does not extract archives or run downloaded code. No checksum or format check can prove that a publisher or model is harmless.</p>
        </div>
      </section>
    {:else}
      <section class="settings-scroll flex-1 overflow-y-auto px-6 py-8 max-[760px]:px-4">
        <div class="mx-auto max-w-4xl">
          <div class="mb-8">
            <h1 class="text-2xl font-semibold tracking-tight">Provider settings</h1>
            <p class="mt-2 text-sm leading-6 text-slate-500">API keys are stored only in your operating system keyring. MeshPilot never writes them to SQLite or returns key values to the browser.</p>
            {#if settings.keyring_available === false}<p class="mt-3 rounded-lg border border-amber-300/20 bg-amber-300/5 px-3 py-2 text-xs text-amber-200">The OS keyring is unavailable. Endpoint settings remain editable, but API key changes require a working keyring service.</p>{/if}
          </div>

          <div class="space-y-4">
            {#each keyProviders as provider (provider.field)}
              <section class="settings-card">
                <div class="flex items-start justify-between gap-4">
                  <div>
                    <h2 class="font-medium text-slate-100">{provider.name}</h2>
                    <p class="mt-1 text-xs text-slate-500">{provider.priority}</p>
                  </div>
                  <span class="status-pill" class:status-ready={settings[provider.field]?.is_set}>{settings[provider.field]?.is_set ? 'Key saved' : provider.optional ? 'Optional' : 'Not configured'}</span>
                </div>
                <div class="mt-5 flex gap-2 max-[520px]:flex-col">
                  <input bind:value={secretInputs[provider.field]} type="password" autocomplete="new-password" placeholder={settings[provider.field]?.is_set ? 'Enter a replacement key' : 'Paste API key'} class="key-input" aria-label={`${provider.name} API key`} />
                  <button onclick={() => saveKey(provider.field)} disabled={!secretInputs[provider.field] || savingSecret === provider.field} class="settings-button">{savingSecret === provider.field ? 'Saving…' : 'Save key'}</button>
                  {#if settings[provider.field]?.is_set}<button onclick={() => clearKey(provider.field)} class="clear-button">Remove</button>{/if}
                </div>
              </section>
            {/each}
          </div>

          <section class="settings-card mt-4">
            <h2 class="font-medium text-slate-100">Provider endpoints</h2>
            <p class="mt-1 text-xs text-slate-500">Local services are optional. Credentials in URLs are rejected.</p>
            <div class="mt-4 grid gap-3 md:grid-cols-2">
              <label class="text-xs text-slate-400">Arena API base URL<input bind:value={endpointInputs.arena_base_url} class="key-input mt-1 w-full" /></label>
              <label class="text-xs text-slate-400">Local LMArenaBridge clone path<input bind:value={endpointInputs.arena_bridge_path} class="key-input mt-1 w-full" placeholder="Auto-detect if empty" /></label>
              <label class="text-xs text-slate-400">Ollama OpenAI URL<input bind:value={endpointInputs.ollama_base_url} class="key-input mt-1 w-full" /></label>
              <label class="text-xs text-slate-400">Custom OpenAI-compatible URL<input bind:value={endpointInputs.custom_base_url} class="key-input mt-1 w-full" /></label>
              <label class="text-xs text-slate-400">Custom model ID<input bind:value={endpointInputs.custom_model} class="key-input mt-1 w-full" placeholder="Discover automatically if blank" /></label>
              <label class="text-xs text-slate-400">SearXNG web search URL<input bind:value={endpointInputs.searxng_url} class="key-input mt-1 w-full" placeholder="http://127.0.0.1:8080" /></label>
            </div>
            <div class="mt-4 flex items-center justify-between gap-3">
              <p class="text-xs text-slate-500">Bridge {settings.arena_bridge_installed ? 'installed' : 'not detected'} · {settings.arena_bridge_running ? 'running' : 'stopped'} · Search {searchHealth.healthy ? 'healthy' : searchHealth.configured ? 'unavailable' : 'not configured'}</p>
              <div class="flex gap-2">
                <button onclick={refreshSearchHealth} class="clear-button">Check search</button>
                <button onclick={saveProviderSettings} disabled={savingEndpoints} class="settings-button">{savingEndpoints ? 'Saving…' : 'Save endpoints'}</button>
              </div>
            </div>
          </section>

          <section class="settings-card mt-4">
            <div class="flex flex-wrap items-start justify-between gap-3">
              <div>
                <h2 class="font-medium text-slate-100">Local document knowledge base</h2>
                <p class="mt-1 text-xs text-slate-500">PDF, DOCX, TXT, Markdown, and HTML · up to 15 MiB each · originals are not retained.</p>
                <p class="mt-1 text-xs text-slate-600">{ragStatus.document_count} documents · {ragStatus.chunk_count} chunks · {ragStatus.vector_count} vectors · {ragStatus.semantic_model_loaded ? 'CPU embeddings loaded' : 'BM25 lexical search available'}</p>
              </div>
              <div class="flex flex-wrap gap-2">
                <input bind:value={documentCollection} maxlength="64" class="key-input w-40" aria-label="Document collection" placeholder="Collection" />
                <label class="settings-button cursor-pointer">{uploadingDocument ? 'Indexing…' : 'Add document'}
                  <input type="file" accept=".pdf,.docx,.txt,.md,.markdown,.html,.htm" onchange={uploadDocument} disabled={uploadingDocument} class="sr-only" />
                </label>
              </div>
            </div>
            {#if documents.length}
              <div class="mt-4 divide-y divide-white/5">
                {#each documents as document (document.id)}
                  <div class="flex items-center justify-between gap-3 py-2.5 text-xs">
                    <div class="min-w-0">
                      <p class="truncate text-slate-200">{document.filename}</p>
                      <p class="mt-0.5 text-slate-600">{document.collection} · {document.chunk_count} chunks · {((document.size_bytes || 0) / 1024).toFixed(0)} KiB</p>
                    </div>
                    <button onclick={() => removeDocument(document.id)} class="clear-button">Delete</button>
                  </div>
                {/each}
              </div>
            {:else}
              <p class="mt-4 text-xs text-slate-600">No indexed documents yet. Add files to enable the per-turn Documents option in chat.</p>
            {/if}
          </section>

          <section class="settings-card mt-4">
            <div class="flex flex-wrap items-start justify-between gap-3">
              <div>
                <h2 class="font-medium text-slate-100">Cross-chat memory</h2>
                <p class="mt-1 text-xs text-slate-500">Only facts you add are stored locally. Enable Memory per turn to retrieve relevant facts.</p>
                <p class="mt-1 text-xs text-slate-600">{memoryFacts.length} of 100 facts · credentials and API keys are blocked.</p>
              </div>
            </div>
            <form onsubmit={(event) => { event.preventDefault(); saveMemoryFact(); }} class="mt-4 grid gap-2 sm:grid-cols-[minmax(0,0.8fr)_minmax(0,1.4fr)_auto]">
              <input bind:value={memoryKey} maxlength="80" required class="key-input" aria-label="Memory name" placeholder="Name, e.g. Preferred language" />
              <input bind:value={memoryValue} maxlength="1000" required class="key-input" aria-label="Memory value" placeholder="Fact to remember" />
              <div class="flex gap-2">
                <button type="submit" disabled={savingMemory || !memoryKey.trim() || !memoryValue.trim()} class="settings-button">{savingMemory ? 'Saving…' : editingMemoryId ? 'Update fact' : 'Add fact'}</button>
                {#if editingMemoryId}<button type="button" onclick={() => { editingMemoryId = null; memoryKey = ''; memoryValue = ''; }} class="clear-button">Cancel</button>{/if}
              </div>
            </form>
            {#if memoryFacts.length}
              <div class="mt-3 divide-y divide-white/5">
                {#each memoryFacts as fact (fact.id)}
                  <div class="flex items-start justify-between gap-3 py-3 text-xs">
                    <div class="min-w-0"><p class="font-medium text-slate-200">{fact.key}</p><p class="mt-1 whitespace-pre-wrap break-words text-slate-500">{fact.value}</p></div>
                    <div class="flex shrink-0 gap-2"><button onclick={() => editMemoryFact(fact)} class="clear-button">Edit</button><button onclick={() => removeMemoryFact(fact.id)} class="clear-button">Delete</button></div>
                  </div>
                {/each}
              </div>
            {:else}
              <p class="mt-4 text-xs text-slate-600">No saved facts. Memory is never inferred or added automatically.</p>
            {/if}
          </section>

          <section class="settings-card mt-4">
            <div class="flex flex-wrap items-center justify-between gap-3">
              <div>
                <h2 class="font-medium text-slate-100">Local model catalog</h2>
                <p class="mt-1 text-xs text-slate-500">Search Hugging Face and ModelScope for GGUF files. llama.cpp automatically offloads model layers to CUDA when available, with a CPU fallback.</p>
              </div>
              <span class="status-pill" class:status-ready={localModel.installed}>{localModel.installed ? 'Model installed' : 'Not downloaded'}</span>
            </div>
            <p class="mt-3 break-all text-xs text-slate-600">{localModel.path || 'Model path unavailable'}</p>
            <div class="mt-3 flex flex-wrap items-center gap-2">
              <span class="status-pill" class:status-ready={localModel.gpu_offload_available}>{localModel.runtime}</span>
              {#if localModel.gpu_offload_available && localModel.active_gpu_layers === -1}<span class="status-pill status-ready">All layers offloaded</span>{/if}
            </div>
            {#if localModel.engine_available && !localModel.gpu_offload_available}
              <p class="mt-2 text-[10px] leading-5 text-slate-600">GPU acceleration is not built into this runtime. On NVIDIA, install the CUDA toolkit (including nvcc) and rerun the Nobara installer; CPU inference remains available meanwhile.</p>
            {/if}
            {#if downloadingModel}
              <p class="mt-3 text-xs text-cyan-200" role="status">Model transfer: {downloadProgress?.percent ?? '…'}% ({formatModelSize(downloadProgress?.downloaded_bytes || 0)} / {formatModelSize(downloadProgress?.total_bytes)})</p>
            {/if}
            <form onsubmit={(event) => { event.preventDefault(); searchModels(); }} class="mt-4 flex flex-wrap gap-2">
              <input bind:value={modelSearchQuery} maxlength="120" minlength="2" required class="key-input min-w-[220px] flex-1" aria-label="Search GGUF models" placeholder="Search models, e.g. Qwen 3 4B" />
              <button type="submit" disabled={searchingModels || modelSearchQuery.trim().length < 2} class="settings-button">{searchingModels ? 'Searching hubs…' : 'Search GGUF'}</button>
            </form>
            {#if modelSearchIssues.length}
              <div class="mt-3 space-y-1 text-[11px] text-amber-200/80">
                {#each modelSearchIssues as issue (`${issue.source}:${issue.error}`)}
                  <p>{issue.source}: {issue.error}</p>
                {/each}
              </div>
            {/if}
            {#if modelSearchResults.length}
              <div class="mt-3 max-h-80 space-y-2 overflow-y-auto pr-1">
                {#each modelSearchResults as artifact (artifact.id)}
                  <article class="rounded-lg border border-white/5 bg-white/[0.025] p-3">
                    <div class="flex flex-wrap items-start justify-between gap-3">
                      <div class="min-w-0">
                        <p class="break-all text-xs font-medium text-slate-200">{artifact.model_name}</p>
                        <p class="mt-1 text-[11px] text-slate-500">{artifact.source} · {formatModelSize(artifact.size_bytes)}{artifact.license ? ` · ${artifact.license}` : ''}</p>
                        <p class="mt-1 break-all text-[10px] text-slate-600">{artifact.repository_id} · SHA-256 {artifact.sha256 ? artifact.sha256.slice(0, 12) : 'not provided — download disabled'}</p>
                        {#if artifact.downloads !== null || artifact.likes !== null}
                          <p class="mt-1 text-[10px] text-slate-600">Hub activity: {artifact.downloads ?? '—'} downloads · {artifact.likes ?? '—'} likes</p>
                        {/if}
                      </div>
                      <button onclick={() => downloadCatalogArtifact(artifact)} disabled={downloadingModel || !artifact.sha256 || !artifact.size_bytes || artifact.size_bytes > 256 * 1024 ** 3} title={!artifact.sha256 ? 'Hub did not provide a SHA-256 checksum' : !artifact.size_bytes || artifact.size_bytes > 256 * 1024 ** 3 ? 'File size metadata is missing or exceeds 256 GiB' : 'Verify and install this GGUF'} class="settings-button shrink-0">{downloadingModel ? 'Downloading…' : 'Download & activate'}</button>
                    </div>
                  </article>
                {/each}
              </div>
            {/if}
            <div class="mt-4 flex flex-wrap gap-2">
              <button onclick={downloadModel} disabled={downloadingModel || localModel.installed} class="settings-button">{downloadingModel ? 'Downloading…' : localModel.installed ? 'Model ready' : 'Download Qwen3 GGUF'}</button>
              <label class="settings-button cursor-pointer">Upload GGUF
                <input type="file" accept=".gguf,application/octet-stream" onchange={uploadModel} disabled={downloadingModel || localModel.installed} class="sr-only" />
              </label>
            </div>
            <p class="mt-2 text-[11px] text-slate-600">Nothing downloads until you click. MeshPilot pins the hub revision, restricts transfers to official hub domains, and verifies the hub SHA-256, file size and GGUF header. It never extracts archives or runs downloaded code; weights are parsed only when you explicitly use the Local model. These checks reduce risk, but are not antivirus and cannot guarantee a publisher or model is harmless.</p>
          </section>

          <div class="mt-8 rounded-xl border border-white/5 bg-white/[0.02] p-5">
            <div class="flex items-center justify-between">
              <div>
                <h2 class="text-sm font-medium">Provider availability</h2>
                <p class="mt-1 text-xs text-slate-500">Providers are tried in priority order, with fallback retained after your selected model.</p>
              </div>
              <button onclick={refreshProviders} class="text-xs text-cyan-200 hover:text-cyan-100">Check now</button>
            </div>
            <div class="mt-4 divide-y divide-white/5">
              {#each providerModels as provider}
                {@const health = providerHealth.find((item) => item.provider === provider.provider)}
                <div class="flex items-center justify-between gap-3 py-3 text-sm">
                  <div class="min-w-0">
                    <span class="capitalize text-slate-200">{provider.provider === 'google' ? 'Google AI Studio' : provider.provider}</span>
                    <span class="ml-2 break-words text-xs text-slate-600">{provider.models.join(', ')}</span>
                    {#if health?.last_error}<p class="mt-1 text-[11px] text-rose-300/80">{health.last_error}</p>{/if}
                  </div>
                  <div class="flex shrink-0 items-center gap-3">
                    <span class="text-xs" class:text-emerald-300={health?.status === 'ok'} class:text-amber-300={health?.status === 'degraded'} class:text-slate-500={!provider.configured}>{health?.status || (provider.configured ? 'unknown' : 'not configured')}</span>
                    <button onclick={() => retryOneProvider(provider.provider)} disabled={retryingProvider === provider.provider} class="text-[11px] text-cyan-200 hover:text-cyan-100 disabled:opacity-40">{retryingProvider === provider.provider ? 'Retrying…' : 'Retry'}</button>
                  </div>
                </div>
              {/each}
            </div>
          </div>
          {#if notice}<p class="mt-4 text-sm text-emerald-300" role="status">{notice}</p>{/if}
          {#if errorMessage}<p class="mt-4 text-sm text-rose-200" role="alert">{errorMessage}</p>{/if}
        </div>
      </section>
    {/if}
  </main>
</div>

<style>
  .app-shell {
    position: relative;
    min-height: 100dvh;
    overflow: hidden;
    isolation: isolate;
    background:
      radial-gradient(ellipse at 84% -15%, rgb(137 181 80 / 9%), transparent 42%),
      linear-gradient(135deg, #080a08 0%, #0a0d0a 54%, #090b09 100%);
  }
  .app-shell::before {
    position: fixed;
    z-index: 0;
    inset: 0;
    background-image: linear-gradient(rgb(195 221 163 / 2.2%) 1px, transparent 1px), linear-gradient(90deg, rgb(195 221 163 / 2.2%) 1px, transparent 1px);
    background-size: 42px 42px;
    content: "";
    mask-image: linear-gradient(to bottom, black, transparent 72%);
    pointer-events: none;
  }
  .app-sidebar {
    position: relative;
    z-index: 2;
    width: 252px;
    border-color: var(--mp-line);
    background: linear-gradient(180deg, rgb(14 18 14 / 98%), rgb(10 13 10 / 98%));
    box-shadow: 12px 0 40px rgb(0 0 0 / 16%);
  }
  .app-main { position: relative; z-index: 1; min-height: 100dvh; }
  .app-topbar {
    position: sticky;
    z-index: 3;
    top: 0;
    min-height: 70px;
    border-color: var(--mp-line);
    background: rgb(9 12 9 / 86%);
    backdrop-filter: blur(18px) saturate(140%);
  }
  .app-topbar::after {
    position: absolute;
    right: 28px;
    bottom: -1px;
    left: 28px;
    height: 1px;
    background: linear-gradient(90deg, transparent, rgb(184 238 89 / 24%), transparent);
    content: "";
    pointer-events: none;
  }
  .brand-mark { border-radius: 13px !important; background: linear-gradient(145deg, rgb(184 238 89 / 15%), rgb(184 238 89 / 4%)) !important; box-shadow: inset 0 1px rgb(255 255 255 / 7%), 0 8px 24px rgb(0 0 0 / 24%); }
  .brand-orb { box-shadow: 0 0 20px rgb(184 238 89 / 70%) !important; }
  .nav-item { display: flex; width: 100%; align-items: center; gap: 12px; border: 1px solid transparent; border-radius: 10px; padding: 10px 12px; color: #929b8b; font-size: 13px; text-align: left; transition: background 150ms ease, color 150ms ease, border-color 150ms ease, transform 150ms ease; }
  .nav-item:hover { border-color: rgb(196 226 159 / 8%); background: rgb(255 255 255 / 3%); color: #edf2e8; }
  .nav-item.nav-active { border-color: rgb(184 238 89 / 12%); background: linear-gradient(90deg, rgb(184 238 89 / 11%), rgb(184 238 89 / 4%)); color: var(--mp-accent-soft); box-shadow: inset 2px 0 var(--mp-accent); }
  .chat-selected { background: rgb(184 238 89 / 5%); }
  .chat-workspace { min-height: 0; }
  .chat-scroll, .settings-scroll { overscroll-behavior: contain; scroll-behavior: smooth; }
  .composer-dock { border-color: var(--mp-line); background: linear-gradient(180deg, transparent, rgb(8 10 8 / 68%)); }
  .composer-panel { border-color: var(--mp-line-strong); background: linear-gradient(145deg, rgb(19 25 19 / 96%), rgb(14 18 14 / 96%)); box-shadow: 0 20px 70px rgb(0 0 0 / 28%), inset 0 1px rgb(255 255 255 / 3%); transition: border-color 160ms ease, box-shadow 160ms ease; }
  .composer-panel:focus-within { border-color: rgb(184 238 89 / 42%) !important; box-shadow: 0 0 0 3px rgb(184 238 89 / 5%), 0 20px 70px rgb(0 0 0 / 32%); }
  .model-picker { position: relative; z-index: 5; }
  .model-picker-trigger { display: flex; width: clamp(205px, 27vw, 310px); min-height: 40px; align-items: center; gap: 9px; border: 1px solid var(--mp-line-strong); border-radius: 10px; background: linear-gradient(145deg, #171d15, #111610); padding: 6px 10px; color: var(--mp-text); text-align: left; box-shadow: inset 0 1px rgb(255 255 255 / 4%); transition: border-color 140ms ease, background 140ms ease, box-shadow 140ms ease; }
  .model-picker-trigger:hover, .model-picker-trigger-open { border-color: rgb(184 238 89 / 42%); background: #171e14; }
  .model-picker-trigger:focus-visible { outline: 2px solid rgb(184 238 89 / 75%); outline-offset: 2px; }
  .model-picker-trigger:disabled { cursor: not-allowed; opacity: .5; }
  .model-provider-token { display: grid; width: 23px; height: 23px; flex: 0 0 auto; place-items: center; border: 1px solid rgb(184 238 89 / 18%); border-radius: 7px; background: rgb(184 238 89 / 8%); color: var(--mp-accent-soft); font-size: 8px; font-weight: 800; letter-spacing: .02em; }
  .model-picker-value { min-width: 0; flex: 1; overflow: hidden; color: #e3e9dc; font-size: 11px; font-weight: 550; text-overflow: ellipsis; white-space: nowrap; }
  .model-picker-chevron { width: 7px; height: 7px; flex: 0 0 auto; margin: -4px 3px 0 4px; border-right: 1.5px solid #a8bb84; border-bottom: 1.5px solid #a8bb84; transform: rotate(45deg); transition: transform 140ms ease, margin 140ms ease; }
  .model-picker-chevron-open { margin-top: 4px; transform: rotate(225deg); }
  .model-picker-menu { position: absolute; z-index: 30; top: calc(100% + 8px); right: 0; width: min(380px, calc(100vw - 20px)); max-height: min(440px, 66vh); overflow-y: auto; overscroll-behavior: contain; border: 1px solid rgb(196 226 159 / 17%); border-radius: 13px; background: #10140f; padding: 5px; box-shadow: 0 20px 55px rgb(0 0 0 / 65%), inset 0 1px rgb(255 255 255 / 3%); scrollbar-color: #454f3c #10140f; }
  .model-picker-option { display: flex; width: 100%; min-height: 49px; align-items: center; gap: 10px; border: 1px solid transparent; border-radius: 8px; padding: 7px 9px; color: #d7dfd0; text-align: left; transition: background 120ms ease, border-color 120ms ease; }
  .model-picker-option:hover, .model-picker-option-active { border-color: rgb(184 238 89 / 12%); background: rgb(184 238 89 / 7%); }
  .model-picker-option-selected { color: #f0f5e9; }
  .model-option-provider { display: grid; width: 28px; height: 28px; flex: 0 0 auto; place-items: center; border: 1px solid rgb(196 226 159 / 12%); border-radius: 8px; background: rgb(255 255 255 / 3%); color: #aeb99f; font-size: 8px; font-weight: 800; }
  .model-picker-option-selected .model-option-provider { border-color: rgb(184 238 89 / 25%); background: rgb(184 238 89 / 9%); color: var(--mp-accent-soft); }
  .model-option-copy { display: flex; min-width: 0; flex: 1; flex-direction: column; gap: 2px; }
  .model-option-vendor { color: #849078; font-size: 8px; font-weight: 700; letter-spacing: .12em; text-transform: uppercase; }
  .model-option-name { overflow: hidden; color: #e0e7d8; font-size: 11px; text-overflow: ellipsis; white-space: nowrap; }
  .model-option-check { color: var(--mp-accent); font-size: 13px; font-weight: 700; }
  .welcome-panel { position: relative; padding: 48px 24px; }
  .welcome-mark { border-radius: 20px !important; background: radial-gradient(circle at 30% 25%, rgb(184 238 89 / 18%), rgb(184 238 89 / 4%)) !important; box-shadow: 0 0 70px rgb(184 238 89 / 8%), inset 0 1px rgb(255 255 255 / 8%); }
  .welcome-action { border-color: rgb(184 238 89 / 24%) !important; background: rgb(184 238 89 / 4%); }
  .welcome-action:hover { background: rgb(184 238 89 / 10%) !important; }
  .message-bubble { border: 1px solid transparent; border-radius: 16px; padding: 13px 16px; font-size: 14px; line-height: 1.75; overflow-wrap: anywhere; }
  .user-bubble { border-color: rgb(184 238 89 / 10%); border-top-right-radius: 5px; background: linear-gradient(145deg, rgb(184 238 89 / 9%), rgb(184 238 89 / 4%)); color: #edf2e8; }
  .assistant-bubble { border-left: 2px solid rgb(184 238 89 / 30%); border-radius: 0 14px 14px 0; background: linear-gradient(90deg, rgb(184 238 89 / 3%), transparent 75%); color: #dbe3d2; padding-left: 16px; }
  .settings-card { border: 1px solid var(--mp-line); border-radius: 16px; background: linear-gradient(145deg, rgb(19 24 19 / 88%), rgb(14 18 14 / 90%)); padding: 20px; box-shadow: inset 0 1px rgb(255 255 255 / 2%), 0 16px 42px rgb(0 0 0 / 10%); }
  .settings-card h2 { letter-spacing: -.01em; }
  .status-pill { border: 1px solid rgb(196 226 159 / 9%); border-radius: 999px; background: rgb(148 163 126 / 8%); padding: 5px 9px; color: #a4ad9b; font-size: 10px; font-weight: 600; letter-spacing: .02em; }
  .status-pill.status-ready { border-color: rgb(184 238 89 / 16%); background: rgb(184 238 89 / 9%); color: var(--mp-accent-soft); }
  .key-input { min-width: 0; flex: 1; border: 1px solid var(--mp-line-strong); border-radius: 10px; background: #0b0f0b; padding: 11px 13px; color: var(--mp-text); font-size: 12px; outline: none; transition: border-color 150ms ease, box-shadow 150ms ease, background 150ms ease; }
  .key-input:hover { border-color: rgb(196 226 159 / 24%); }
  .key-input:focus { border-color: rgb(184 238 89 / 54%); background: #0d120d; box-shadow: 0 0 0 3px rgb(184 238 89 / 6%); }
  .key-input::placeholder { color: #65705f; }
  .settings-button { border: 1px solid rgb(184 238 89 / 28%); border-radius: 10px; background: linear-gradient(135deg, #c4f26c, #a7df4a); padding: 10px 14px; color: #11170a; font-size: 12px; font-weight: 700; white-space: nowrap; box-shadow: inset 0 1px rgb(255 255 255 / 34%), 0 6px 18px rgb(125 171 51 / 12%); transition: filter 140ms ease, transform 140ms ease, box-shadow 140ms ease; }
  .settings-button:hover { filter: brightness(1.08); box-shadow: inset 0 1px rgb(255 255 255 / 42%), 0 8px 22px rgb(125 171 51 / 22%); transform: translateY(-1px); }
  .settings-button:active { filter: brightness(.96); transform: translateY(0); }
  .settings-button:disabled { cursor: not-allowed; filter: grayscale(.55); opacity: .45; transform: none; box-shadow: none; }
  .clear-button { border: 1px solid var(--mp-line-strong); border-radius: 10px; background: rgb(255 255 255 / 2%); padding: 10px 12px; color: #c0c8b9; font-size: 12px; transition: border-color 140ms ease, background 140ms ease, color 140ms ease; }
  .clear-button:hover { border-color: rgb(184 238 89 / 28%); background: rgb(184 238 89 / 5%); color: var(--mp-accent-soft); }
  button { -webkit-tap-highlight-color: transparent; }
  button:disabled { cursor: not-allowed; }
  .typing-dot { width: 6px; height: 6px; border-radius: 50%; background: var(--mp-accent); animation: pulse 1s infinite ease-in-out; }
  .delay-1 { animation-delay: .15s; }
  .delay-2 { animation-delay: .3s; }
  @keyframes pulse { 0%, 80%, 100% { opacity: .25; transform: translateY(0); } 40% { opacity: 1; transform: translateY(-3px); } }
  :global(.markdown-content p) { margin: 0 0 .75rem; }
  :global(.markdown-content p:last-child) { margin-bottom: 0; }
  :global(.markdown-content a) { color: var(--mp-accent-soft); text-decoration: underline; text-underline-offset: 3px; }
  :global(.markdown-content ul), :global(.markdown-content ol) { margin: .5rem 0 .75rem 1.25rem; }
  :global(.markdown-content ul) { list-style: disc; }
  :global(.markdown-content ol) { list-style: decimal; }
  :global(.markdown-content blockquote) { margin: .75rem 0; border-left: 2px solid #59634f; padding-left: 1rem; color: var(--mp-muted); }
  :global(.code-block) { position: relative; margin: .75rem 0; }
  :global(.code-block pre) { overflow-x: auto; margin: 0; border: 1px solid var(--mp-line); border-radius: 10px; background: #080b08; padding: 38px 14px 14px; font-size: 12px; line-height: 1.6; }
  :global(.copy-code-button) { position: absolute; top: 8px; right: 8px; z-index: 1; border: 1px solid var(--mp-line-strong); border-radius: 7px; background: #151b14; padding: 4px 9px; color: #a6b09d; font-size: 10px; cursor: pointer; }
  :global(.copy-code-button:hover) { border-color: rgb(184 238 89 / 30%); color: var(--mp-accent-soft); }
  :global(.markdown-content code:not(.hljs)) { border-radius: 4px; background: rgb(148 163 126 / 12%); padding: 2px 5px; font-size: .9em; }
  :global(.markdown-content h1), :global(.markdown-content h2), :global(.markdown-content h3) { margin: .8rem 0 .5rem; font-weight: 650; color: #f1f5eb; }
  :global(.markdown-content h1) { font-size: 1.4rem; }
  :global(.markdown-content h2) { font-size: 1.2rem; }
  :global(.markdown-content h3) { font-size: 1.05rem; }
  :global(.markdown-content table) { width: 100%; border-collapse: collapse; margin: .75rem 0; }
  :global(.markdown-content th), :global(.markdown-content td) { border: 1px solid var(--mp-line); padding: 7px 10px; text-align: left; }
  .model-library-scroll { overscroll-behavior: contain; scroll-behavior: smooth; }
  .library-hero { display: flex; align-items: flex-end; justify-content: space-between; gap: 24px; }
  .active-model-card { display: flex; width: min(320px, 38%); min-width: 235px; align-items: center; gap: 12px; border: 1px solid var(--mp-line-strong); border-radius: 13px; background: linear-gradient(145deg, rgb(20 26 19 / 94%), rgb(13 17 13 / 94%)); padding: 13px 14px; box-shadow: inset 0 1px rgb(255 255 255 / 3%), 0 12px 30px rgb(0 0 0 / 16%); }
  .active-model-icon { display: grid; width: 36px; height: 36px; flex: 0 0 auto; place-items: center; border: 1px solid rgb(184 238 89 / 16%); border-radius: 10px; background: rgb(184 238 89 / 8%); color: var(--mp-accent-soft); font-size: 13px; font-weight: 800; }
  .model-live-dot { width: 7px; height: 7px; flex: 0 0 auto; border-radius: 50%; background: #59634f; }
  .model-live-dot.model-live { background: var(--mp-accent); box-shadow: 0 0 12px rgb(184 238 89 / 65%); }
  .library-search-panel { overflow: hidden; border: 1px solid var(--mp-line-strong); border-radius: 15px; background: linear-gradient(145deg, rgb(18 23 18 / 97%), rgb(13 17 13 / 97%)); box-shadow: 0 16px 48px rgb(0 0 0 / 16%), inset 0 1px rgb(255 255 255 / 3%); }
  .library-search-form { display: flex; min-height: 68px; align-items: center; gap: 12px; padding: 12px 14px 12px 18px; }
  .search-glyph { color: var(--mp-accent-soft); font-size: 26px; line-height: 1; transform: rotate(-20deg); }
  .library-search-input { width: 100%; min-width: 0; flex: 1; border: 0; background: transparent; color: var(--mp-text); font-size: 14px; outline: none; }
  .library-search-input::placeholder { color: #727c6d; }
  .library-search-input:focus-visible { outline: none; }
  .search-submit { padding-right: 17px; padding-left: 17px; }
  .library-toolbar { display: flex; min-height: 49px; align-items: center; justify-content: space-between; gap: 12px; border-top: 1px solid var(--mp-line); padding: 7px 14px; }
  .source-filters { display: flex; flex-wrap: wrap; gap: 5px; }
  .source-filter { border: 1px solid transparent; border-radius: 7px; padding: 6px 9px; color: #899283; font-size: 10px; transition: 140ms ease; }
  .source-filter:hover { border-color: var(--mp-line); color: #d1dac7; }
  .source-filter-active { border-color: rgb(184 238 89 / 16%); background: rgb(184 238 89 / 7%); color: var(--mp-accent-soft); }
  .hub-notices { display: grid; gap: 5px; border: 1px solid rgb(235 179 84 / 14%); border-radius: 10px; background: rgb(235 179 84 / 4%); padding: 10px 12px; color: #c5ac7b; font-size: 10px; }
  .model-result-card { overflow: hidden; border: 1px solid var(--mp-line); border-radius: 14px; background: linear-gradient(180deg, rgb(18 23 18 / 96%), rgb(13 17 13 / 98%)); box-shadow: 0 14px 38px rgb(0 0 0 / 16%), inset 0 1px rgb(255 255 255 / 3%); transition: transform 170ms ease, border-color 170ms ease, box-shadow 170ms ease; }
  .model-result-card:hover { transform: translateY(-3px); border-color: rgb(184 238 89 / 28%); box-shadow: 0 18px 48px rgb(0 0 0 / 28%), 0 0 0 1px rgb(184 238 89 / 5%); }
  .model-cover { position: relative; display: flex; height: 142px; flex-direction: column; justify-content: space-between; overflow: hidden; isolation: isolate; border-bottom: 1px solid var(--mp-line); background: radial-gradient(ellipse at 76% 40%, rgb(132 168 72 / 25%), transparent 52%), linear-gradient(132deg, #222b1d, #111710 57%, #0c100c); padding: 13px 15px 11px; }
  .model-cover::before { position: absolute; z-index: -2; inset: 0; background-image: linear-gradient(rgb(222 238 195 / 6%) 1px, transparent 1px), linear-gradient(90deg, rgb(222 238 195 / 6%) 1px, transparent 1px); background-size: 24px 24px; content: ""; mask-image: radial-gradient(ellipse at 73% 48%, black, transparent 76%); }
  .model-cover::after { position: absolute; z-index: -1; right: -50px; bottom: -110px; width: 245px; height: 245px; border: 1px solid rgb(197 236 144 / 17%); border-radius: 50%; box-shadow: 0 0 0 22px rgb(197 236 144 / 3%), 0 0 0 47px rgb(197 236 144 / 3%), 0 0 0 73px rgb(197 236 144 / 2%); content: ""; }
  .model-cover-hf { background-color: #161c15; }
  .model-cover-ms { background-image: radial-gradient(ellipse at 74% 35%, rgb(110 202 169 / 19%), transparent 50%), linear-gradient(132deg, #1a2924, #111813 57%, #0c100c); }
  .cover-topline, .cover-bottomline { display: flex; justify-content: space-between; gap: 10px; color: #84917c; font-size: 8px; font-weight: 700; letter-spacing: .13em; }
  .cover-center { display: flex; align-items: center; gap: 11px; }
  .cover-monogram { display: grid; width: 42px; height: 42px; place-items: center; border: 1px solid rgb(204 239 157 / 27%); border-radius: 12px; background: rgb(184 238 89 / 9%); color: #d2f69d; font-size: 14px; font-weight: 800; letter-spacing: -.04em; box-shadow: 0 0 24px rgb(184 238 89 / 8%), inset 0 1px rgb(255 255 255 / 7%); }
  .cover-quant { color: rgb(231 240 220 / 82%); font-size: 11px; font-weight: 700; letter-spacing: .09em; }
  .cover-bottomline { color: #6d7864; font-size: 7px; }
  .model-card-body { padding: 14px; }
  .model-card-title { overflow: hidden; color: #e6ebdf; font-size: 12px; font-weight: 650; line-height: 1.5; text-overflow: ellipsis; white-space: nowrap; }
  .quant-pill { flex: 0 0 auto; border: 1px solid rgb(184 238 89 / 14%); border-radius: 6px; background: rgb(184 238 89 / 6%); padding: 4px 6px; color: #bedf8e; font-size: 8px; font-weight: 700; letter-spacing: .05em; }
  .model-card-metadata { display: flex; flex-wrap: wrap; gap: 6px; margin-top: 13px; }
  .model-card-metadata span { border: 1px solid var(--mp-line); border-radius: 5px; padding: 4px 6px; color: #929b89; font-size: 9px; }
  .model-card-hash { overflow: hidden; margin-top: 12px; color: #66705f; font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 9px; text-overflow: ellipsis; white-space: nowrap; }
  .model-install-button { display: flex; width: 100%; align-items: center; justify-content: space-between; margin-top: 13px; padding: 9px 11px; }
  .model-install-button:disabled { filter: grayscale(.7); }
  .library-empty-state { display: flex; min-height: 250px; flex-direction: column; align-items: center; justify-content: center; border: 1px dashed var(--mp-line-strong); border-radius: 14px; background: radial-gradient(ellipse at 50% 50%, rgb(184 238 89 / 4%), transparent 55%); padding: 28px 20px; text-align: center; }
  .empty-state-mark { display: grid; width: 44px; height: 44px; place-items: center; border: 1px solid rgb(184 238 89 / 16%); border-radius: 13px; background: rgb(184 238 89 / 6%); color: var(--mp-accent-soft); font-size: 17px; font-weight: 750; }
  .library-empty-state h2 { margin-top: 14px; color: #e0e7d8; font-size: 13px; font-weight: 650; }
  .library-empty-state p { margin-top: 6px; color: #7c8674; font-size: 11px; }
  .quick-searches { display: flex; flex-wrap: wrap; justify-content: center; gap: 7px; margin-top: 16px; }
  .quick-searches button { border: 1px solid var(--mp-line-strong); border-radius: 7px; padding: 6px 10px; color: #a4ad99; font-size: 10px; transition: 140ms ease; }
  .quick-searches button:hover { border-color: rgb(184 238 89 / 24%); background: rgb(184 238 89 / 5%); color: var(--mp-accent-soft); }
  .transfer-panel { border: 1px solid rgb(184 238 89 / 19%); border-radius: 12px; background: rgb(184 238 89 / 4%); padding: 13px 15px; }
  .transfer-track { height: 4px; overflow: hidden; border-radius: 999px; background: rgb(255 255 255 / 7%); }
  .transfer-track span { display: block; height: 100%; border-radius: inherit; background: linear-gradient(90deg, #92c744, #d5f890); box-shadow: 0 0 12px rgb(184 238 89 / 45%); transition: width 250ms ease; }
  .model-library-footer { display: flex; align-items: center; justify-content: space-between; gap: 18px; border: 1px solid var(--mp-line); border-radius: 12px; background: rgb(255 255 255 / 1.5%); padding: 14px 15px; }
  .model-library-footer .clear-button { padding: 8px 10px; font-size: 10px; }
  .library-safety-note { color: #687263; font-size: 9px; line-height: 1.6; }
  @media (max-width: 760px) {
    .app-sidebar { width: 76px; }
    .app-topbar { min-height: 64px; }
    .app-topbar::after { right: 16px; left: 16px; }
    .composer-dock { padding-bottom: max(14px, env(safe-area-inset-bottom)); }
  }
  @media (max-width: 760px) {
    .library-hero { align-items: flex-start; flex-direction: column; gap: 16px; }
    .active-model-card { width: min(100%, 390px); }
    .model-library-scroll { padding-top: 24px; }
    .model-library-footer { align-items: flex-start; flex-direction: column; }
  }
  @media (max-width: 520px) {
    .app-sidebar { width: 60px; padding-right: 8px; padding-left: 8px; }
    .app-topbar { gap: 10px; padding-right: 12px; padding-left: 12px; }
    .model-picker-trigger { width: min(56vw, 260px); min-height: 38px; }
    .model-picker-menu { width: min(360px, calc(100vw - 16px)); max-height: 62vh; }
    .model-picker-option { min-height: 46px; }
    .welcome-panel { min-height: 54vh; padding-right: 10px; padding-left: 10px; }
    .settings-card { padding: 15px; }
    .composer-dock { padding-right: 12px; padding-left: 12px; }
    .composer-panel { padding: 10px; }
    .library-search-form { min-height: 60px; gap: 8px; padding: 10px; }
    .search-glyph { font-size: 22px; }
    .library-search-input { font-size: 12px; }
    .search-submit { padding: 9px 10px; font-size: 10px; }
    .library-toolbar { align-items: flex-start; flex-direction: column; padding: 9px 10px; }
    .source-filters { gap: 2px; }
    .source-filter { padding: 6px 7px; font-size: 9px; }
    .model-cover { height: 128px; }
    .model-library-footer > div:last-child { width: 100%; }
  }
</style>
