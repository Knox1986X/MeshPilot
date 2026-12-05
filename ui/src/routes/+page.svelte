<script>
  import { onMount, tick } from 'svelte';
  import {
    createChat,
    deleteChat as removeChat,
    getChat,
    getModels,
    getProviderHealth,
    getSettings,
    listChats,
    regenerateChat,
    stopChat,
    streamChat,
    updateSettings,
  } from '../lib/api.js';
  import { readEventStream } from '../lib/streaming.js';
  import { renderMarkdown } from '../lib/markdown.js';

  let activeTab = $state('chat');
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
  let settings = $state({ google_api_key: { is_set: false }, groq_api_key: { is_set: false } });
  let googleKey = $state('');
  let groqKey = $state('');
  let savingGoogle = $state(false);
  let savingGroq = $state(false);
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

  onMount(() => {
    refreshSettings();
    refreshProviders();
    refreshChats();
    routeFromLocation(true);
    window.addEventListener('keydown', onShortcut);
    window.addEventListener('popstate', onPopState);
    return () => {
      window.removeEventListener('keydown', onShortcut);
      window.removeEventListener('popstate', onPopState);
    };
  });

  async function refreshSettings() {
    try {
      settings = await getSettings();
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
        edit_from_message_id: editingMessage?.id || null,
      });
      await readEventStream(stream, (event) => {
        if (event.type === 'user_saved') {
          messages[userIndex].id = event.message.id;
        } else if (event.type === 'token') {
          messages[assistantIndex].content += event.content;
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
      const response = await regenerateChat(chatId, selectedModel);
      messages[lastIndex] = { ...messages[lastIndex], ...response };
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

  async function saveKey(provider) {
    const field = provider === 'google' ? 'google_api_key' : 'groq_api_key';
    if (provider === 'google') savingGoogle = true;
    else savingGroq = true;
    errorMessage = '';
    try {
      settings = await updateSettings({ [field]: provider === 'google' ? googleKey : groqKey });
      googleKey = '';
      groqKey = '';
      notice = `${provider === 'google' ? 'Google AI Studio' : 'Groq'} key saved to the OS keyring.`;
      await refreshProviders();
      await refreshChats();
    } catch (error) {
      errorMessage = error.message;
    } finally {
      if (provider === 'google') savingGoogle = false;
      else savingGroq = false;
    }
  }

  async function clearKey(provider) {
    const field = provider === 'google' ? 'google_api_key' : 'groq_api_key';
    try {
      settings = await updateSettings({ [field]: '' });
      notice = `${provider === 'google' ? 'Google AI Studio' : 'Groq'} key removed from the OS keyring.`;
      await refreshProviders();
    } catch (error) {
      errorMessage = error.message;
    }
  }
</script>

<svelte:head>
  <title>MeshPilot</title>
  <meta name="description" content="Private, multi-provider AI chat running locally." />
</svelte:head>

<div class="flex min-h-screen bg-[#0b1020] text-slate-100">
  <aside class="flex w-64 shrink-0 flex-col border-r border-white/5 bg-[#0e1425] px-4 py-5 max-[760px]:w-[76px] max-[760px]:px-3">
    <button onclick={newChat} class="flex items-center gap-3 px-2 text-left">
      <div class="grid h-10 w-10 shrink-0 place-items-center rounded-xl bg-cyan-400/10 ring-1 ring-cyan-300/25">
        <span class="h-3.5 w-3.5 rounded-full bg-cyan-300 shadow-[0_0_20px_rgba(103,232,249,0.8)]"></span>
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
        {#each ['google', 'groq'] as provider}
          {@const state = providerHealth.find((item) => item.provider === provider)}
          <div class="flex items-center gap-2 text-xs text-slate-400">
            <span class="h-1.5 w-1.5 rounded-full" class:bg-emerald-400={state?.configured} class:bg-slate-600={!state?.configured}></span>
            <span class="capitalize">{provider === 'google' ? 'Google AI Studio' : 'Groq'}</span>
          </div>
        {/each}
      </div>
      <p class="mt-5 text-[10px] text-slate-600">Phase 3 · Full chat</p>
    </div>
  </aside>

  <main class="flex min-w-0 flex-1 flex-col">
    <header class="flex min-h-[72px] items-center justify-between gap-4 border-b border-white/5 px-7 py-3 max-[760px]:px-4">
      <div class="min-w-0">
        <p class="truncate text-sm font-semibold text-slate-100">{activeTab === 'chat' ? chatTitle : 'Settings'}</p>
        <p class="mt-0.5 text-xs text-slate-500">{activeTab === 'chat' ? 'Conversation saved locally' : 'Credentials stay on this device'}</p>
      </div>
      {#if activeTab === 'chat'}
        <label class="flex shrink-0 items-center gap-2 text-xs text-slate-500">
          <span class="max-[520px]:hidden">Model</span>
          <select value={selectedModel} onchange={(event) => changeModel(event.currentTarget.value)} disabled={!configuredModels.length} class="max-w-56 rounded-lg border border-white/10 bg-[#111a2e] px-3 py-2 text-xs text-slate-200 outline-none focus:border-cyan-300/40 disabled:opacity-50">
            {#if !configuredModels.length}<option value="">Auto failover</option>{/if}
            {#each configuredModels as item (item.value)}
              <option value={item.value}>{item.provider} · {item.model}</option>
            {/each}
          </select>
        </label>
      {/if}
    </header>

    {#if activeTab === 'chat'}
      <section class="flex min-h-0 flex-1 flex-col">
        <div class="flex-1 overflow-y-auto px-6 py-8 max-[760px]:px-4">
          <div class="mx-auto flex max-w-3xl flex-col gap-7">
            {#if loadingChat}
              <div class="my-auto flex min-h-[40vh] items-center justify-center text-sm text-slate-500">Loading conversation…</div>
            {:else if messages.length === 0}
              <div class="my-auto flex min-h-[45vh] flex-col items-center justify-center text-center">
                <div class="mb-5 grid h-16 w-16 place-items-center rounded-2xl border border-cyan-300/15 bg-cyan-300/5 text-2xl text-cyan-200">✳</div>
                <h1 class="text-2xl font-semibold tracking-tight">A better way to work with AI.</h1>
                <p class="mt-3 max-w-md text-sm leading-6 text-slate-500">Add a Google AI Studio or Groq API key in Settings. MeshPilot will try providers in order and fail over automatically.</p>
                <button onclick={() => navigate('/settings')} class="mt-6 rounded-lg border border-cyan-300/20 px-4 py-2.5 text-sm text-cyan-200 transition hover:bg-cyan-300/10">Configure providers</button>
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

        <div class="border-t border-white/5 px-6 pb-6 pt-4 max-[760px]:px-4">
          <div class="mx-auto max-w-3xl">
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
            <div class="rounded-2xl border border-white/10 bg-[#111a2e] p-3 shadow-xl shadow-black/10 focus-within:border-cyan-300/30">
              <textarea
                bind:this={composer}
                bind:value={draft}
                onkeydown={(event) => { if ((event.ctrlKey || event.metaKey) && event.key === 'Enter') { event.preventDefault(); sendMessage(); } }}
                rows="2"
                placeholder="Message MeshPilot…"
                aria-label="Message MeshPilot"
                class="max-h-48 min-h-14 w-full resize-y bg-transparent px-2 py-1 text-sm leading-6 text-slate-100 outline-none placeholder:text-slate-600"
              ></textarea>
              <div class="flex items-center justify-between px-1 pt-2">
                <span class="text-[11px] text-slate-600">Ctrl + Enter to send · Ctrl + K for a new chat</span>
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
    {:else}
      <section class="flex-1 overflow-y-auto px-6 py-8 max-[760px]:px-4">
        <div class="mx-auto max-w-3xl">
          <div class="mb-8">
            <h1 class="text-2xl font-semibold tracking-tight">Provider settings</h1>
            <p class="mt-2 text-sm leading-6 text-slate-500">API keys are stored only in your operating system keyring. MeshPilot never writes them to SQLite or returns key values to the browser.</p>
          </div>

          <div class="space-y-4">
            <section class="settings-card">
              <div class="flex items-start justify-between gap-4">
                <div>
                  <h2 class="font-medium text-slate-100">Google AI Studio</h2>
                  <p class="mt-1 text-xs text-slate-500">Priority 1 · Gemini 2.5 Flash</p>
                </div>
                <span class="status-pill" class:status-ready={settings.google_api_key?.is_set}>{settings.google_api_key?.is_set ? 'Key saved' : 'Not configured'}</span>
              </div>
              <div class="mt-5 flex gap-2 max-[520px]:flex-col">
                <input bind:value={googleKey} type="password" autocomplete="new-password" placeholder={settings.google_api_key?.is_set ? 'Enter a replacement key' : 'Paste your API key'} class="key-input" aria-label="Google AI Studio API key" />
                <button onclick={() => saveKey('google')} disabled={!googleKey || savingGoogle} class="settings-button">{savingGoogle ? 'Saving…' : 'Save key'}</button>
                {#if settings.google_api_key?.is_set}<button onclick={() => clearKey('google')} class="clear-button">Remove</button>{/if}
              </div>
            </section>

            <section class="settings-card">
              <div class="flex items-start justify-between gap-4">
                <div>
                  <h2 class="font-medium text-slate-100">Groq</h2>
                  <p class="mt-1 text-xs text-slate-500">Priority 2 · OpenAI-compatible API</p>
                </div>
                <span class="status-pill" class:status-ready={settings.groq_api_key?.is_set}>{settings.groq_api_key?.is_set ? 'Key saved' : 'Not configured'}</span>
              </div>
              <div class="mt-5 flex gap-2 max-[520px]:flex-col">
                <input bind:value={groqKey} type="password" autocomplete="new-password" placeholder={settings.groq_api_key?.is_set ? 'Enter a replacement key' : 'Paste your API key'} class="key-input" aria-label="Groq API key" />
                <button onclick={() => saveKey('groq')} disabled={!groqKey || savingGroq} class="settings-button">{savingGroq ? 'Saving…' : 'Save key'}</button>
                {#if settings.groq_api_key?.is_set}<button onclick={() => clearKey('groq')} class="clear-button">Remove</button>{/if}
              </div>
            </section>
          </div>

          <div class="mt-8 rounded-xl border border-white/5 bg-white/[0.02] p-5">
            <div class="flex items-center justify-between">
              <div>
                <h2 class="text-sm font-medium">Provider availability</h2>
                <p class="mt-1 text-xs text-slate-500">A health check contacts configured providers.</p>
              </div>
              <button onclick={refreshProviders} class="text-xs text-cyan-200 hover:text-cyan-100">Check now</button>
            </div>
            <div class="mt-4 divide-y divide-white/5">
              {#each providerModels as provider}
                {@const health = providerHealth.find((item) => item.provider === provider.provider)}
                <div class="flex items-center justify-between py-3 text-sm">
                  <div>
                    <span class="capitalize text-slate-200">{provider.provider === 'google' ? 'Google AI Studio' : provider.provider}</span>
                    <span class="ml-2 text-xs text-slate-600">{provider.models.join(', ')}</span>
                  </div>
                  <span class="text-xs" class:text-emerald-300={provider.configured && health?.status === 'ok'} class:text-amber-300={provider.configured && health?.status === 'degraded'} class:text-slate-500={!provider.configured}>{health?.status || (provider.configured ? 'unknown' : 'not configured')}</span>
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
  .nav-item { display: flex; width: 100%; align-items: center; gap: 12px; border-radius: 10px; padding: 10px 12px; color: #94a3b8; font-size: 13px; text-align: left; transition: 150ms ease; }
  .nav-item:hover { background: rgb(255 255 255 / 4%); color: #e2e8f0; }
  .nav-item.nav-active { background: rgb(103 232 249 / 8%); color: #a5f3fc; }
  .chat-selected { background: rgb(255 255 255 / 5%); }
  .message-bubble { border-radius: 16px; padding: 13px 16px; font-size: 14px; line-height: 1.7; overflow-wrap: anywhere; }
  .user-bubble { background: #17243a; color: #e2e8f0; border-top-right-radius: 5px; }
  .assistant-bubble { background: transparent; color: #dbe3ef; padding-left: 0; }
  .settings-card { border: 1px solid rgb(255 255 255 / 7%); border-radius: 14px; background: rgb(255 255 255 / 2%); padding: 20px; }
  .status-pill { border-radius: 999px; background: rgb(148 163 184 / 10%); padding: 5px 9px; color: #94a3b8; font-size: 10px; }
  .status-pill.status-ready { background: rgb(52 211 153 / 10%); color: #6ee7b7; }
  .key-input { min-width: 0; flex: 1; border: 1px solid rgb(255 255 255 / 9%); border-radius: 9px; background: #0c1424; padding: 10px 12px; color: #e2e8f0; font-size: 12px; outline: none; }
  .key-input:focus { border-color: rgb(103 232 249 / 45%); }
  .key-input::placeholder { color: #64748b; }
  .settings-button { border-radius: 9px; background: #67e8f9; padding: 10px 14px; color: #0f172a; font-size: 12px; font-weight: 600; white-space: nowrap; }
  .settings-button:hover { background: #a5f3fc; }
  .settings-button:disabled { cursor: not-allowed; opacity: .45; }
  .clear-button { border: 1px solid rgb(255 255 255 / 9%); border-radius: 9px; padding: 10px 12px; color: #cbd5e1; font-size: 12px; }
  .clear-button:hover { border-color: rgb(251 113 133 / 35%); color: #fda4af; }
  .typing-dot { width: 6px; height: 6px; border-radius: 50%; background: #67e8f9; animation: pulse 1s infinite ease-in-out; }
  .delay-1 { animation-delay: .15s; }
  .delay-2 { animation-delay: .3s; }
  @keyframes pulse { 0%, 80%, 100% { opacity: .25; transform: translateY(0); } 40% { opacity: 1; transform: translateY(-3px); } }
  :global(.markdown-content p) { margin: 0 0 .75rem; }
  :global(.markdown-content p:last-child) { margin-bottom: 0; }
  :global(.markdown-content a) { color: #67e8f9; text-decoration: underline; text-underline-offset: 3px; }
  :global(.markdown-content ul), :global(.markdown-content ol) { margin: .5rem 0 .75rem 1.25rem; }
  :global(.markdown-content ul) { list-style: disc; }
  :global(.markdown-content ol) { list-style: decimal; }
  :global(.markdown-content blockquote) { margin: .75rem 0; border-left: 2px solid #475569; padding-left: 1rem; color: #94a3b8; }
  :global(.code-block) { position: relative; margin: .75rem 0; }
  :global(.code-block pre) { overflow-x: auto; margin: 0; border: 1px solid rgb(255 255 255 / 7%); border-radius: 10px; background: #080d17; padding: 38px 14px 14px; font-size: 12px; line-height: 1.6; }
  :global(.copy-code-button) { position: absolute; top: 8px; right: 8px; z-index: 1; border: 1px solid rgb(255 255 255 / 10%); border-radius: 6px; background: #111a2e; padding: 3px 8px; color: #94a3b8; font-size: 10px; cursor: pointer; }
  :global(.copy-code-button:hover) { border-color: rgb(103 232 249 / 30%); color: #a5f3fc; }
  :global(.markdown-content code:not(.hljs)) { border-radius: 4px; background: rgb(148 163 184 / 12%); padding: 2px 5px; font-size: .9em; }
  :global(.markdown-content h1), :global(.markdown-content h2), :global(.markdown-content h3) { margin: .8rem 0 .5rem; font-weight: 600; color: #f1f5f9; }
  :global(.markdown-content h1) { font-size: 1.4rem; }
  :global(.markdown-content h2) { font-size: 1.2rem; }
  :global(.markdown-content h3) { font-size: 1.05rem; }
  :global(.markdown-content table) { width: 100%; border-collapse: collapse; margin: .75rem 0; }
  :global(.markdown-content th), :global(.markdown-content td) { border: 1px solid rgb(255 255 255 / 10%); padding: 6px 9px; text-align: left; }
  @media (max-width: 520px) { .settings-card { padding: 15px; } }
</style>
