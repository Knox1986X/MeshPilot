import { For, Show, createSignal, onMount } from "solid-js";
import { Bot, Loader2, Send, Sparkles, Terminal } from "lucide-solid";
import { TopBar } from "../components/TopBar";
import { EmptyState } from "../components/EmptyState";
import { useApp } from "../lib/app";
import { useI18n } from "../lib/i18n";
import { api, errorMessage } from "../lib/api";
import type { AiStatus, JournalMatch } from "../lib/types";

const suggestions = [
  "What should I fix first on this machine?",
  "Why does suspend sometimes fail on this laptop?",
  "Explain these kernel errors and what to do about them.",
];

export default function Ai() {
  const app = useApp();
  const { t } = useI18n();
  const [status, setStatus] = createSignal<AiStatus | null>(null);
  const [matches, setMatches] = createSignal<JournalMatch[]>([]);
  const [prompt, setPrompt] = createSignal("");
  const [answer, setAnswer] = createSignal<string>("");
  const [busy, setBusy] = createSignal(false);
  const [loadingReport, setLoadingReport] = createSignal(true);

  onMount(async () => {
    if (!app.summary()) await app.scan();
    try {
      setStatus(await api.aiStatus());
      setMatches(await api.aiReport());
    } catch (error) {
      app.toast("error", errorMessage(error));
    } finally {
      setLoadingReport(false);
    }
  });

  const ask = async (question: string) => {
    if (!question.trim()) return;
    setBusy(true);
    setAnswer("");
    try {
      setAnswer(await api.aiAsk(question));
    } catch (error) {
      app.toast("error", errorMessage(error));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div class="flex h-full flex-col">
      <TopBar title={t("ai.title")} subtitle={t("ai.subtitle")} />
      <div class="flex-1 space-y-5 overflow-y-auto p-6">
        <section class="grid gap-4 lg:grid-cols-3">
          <div class="panel p-4">
            <p class="flex items-center gap-2 text-sm font-medium text-slate-200">
              <Bot size={15} class="text-accent-300" /> {t("settings.ai")}
            </p>
            <Show when={status()} fallback={<p class="mt-2 text-xs text-slate-500">{t("common.loading")}</p>}>
              {(current) => (
                <div class="mt-2 space-y-1 text-xs text-slate-400">
                  <p class={current().enabled && current().reachable ? "text-emerald-400" : "text-amber-300"}>
                    {current().enabled && current().reachable ? t("ai.enabled") : t("ai.disabled")}
                  </p>
                  <p class="font-mono text-[11px] text-slate-500">
                    {current().model} @ {current().endpoint}
                  </p>
                  <p class="text-[11px] text-slate-500">
                    {current().patterns} known kernel patterns are matched offline.
                  </p>
                </div>
              )}
            </Show>
          </div>
          <div class="panel p-4 lg:col-span-2">
            <p class="flex items-center gap-2 text-sm font-medium text-slate-200">
              <Terminal size={15} class="text-accent-300" /> Journal analysis
            </p>
            <Show
              when={matches().length > 0}
              fallback={
                <EmptyState
                  loading={loadingReport()}
                  message={loadingReport() ? t("common.loading") : "No known error patterns in this boot's journal."}
                />
              }
            >
              <ul class="mt-2 space-y-2">
                <For each={matches()}>
                  {(match) => (
                    <li class="rounded-lg border border-surface-600/60 bg-surface-900/50 p-2.5 text-xs">
                      <p class="font-medium text-amber-300">{match.title}</p>
                      <p class="text-slate-400">{match.advice}</p>
                      <code class="mt-1 block truncate font-mono text-[10px] text-slate-600">{match.line}</code>
                    </li>
                  )}
                </For>
              </ul>
            </Show>
          </div>
        </section>

        <section class="panel p-4">
          <p class="flex items-center gap-2 text-sm font-medium text-slate-200">
            <Sparkles size={15} class="text-accent-300" /> {t("ai.ask")}
          </p>
          <div class="mt-3 flex flex-wrap gap-2">
            <For each={suggestions}>
              {(suggestion) => (
                <button
                  type="button"
                  class="btn btn-ghost text-[11px]"
                  onClick={() => {
                    setPrompt(suggestion);
                    void ask(suggestion);
                  }}
                >
                  {suggestion}
                </button>
              )}
            </For>
          </div>
          <div class="mt-3 flex gap-2">
            <input
              class="field"
              placeholder={t("ai.placeholder")}
              value={prompt()}
              onInput={(event) => setPrompt(event.currentTarget.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") void ask(prompt());
              }}
            />
            <button type="button" class="btn btn-primary" disabled={busy()} onClick={() => ask(prompt())}>
              <Show when={busy()} fallback={<Send size={14} />}>
                <Loader2 size={14} class="animate-spin" />
              </Show>
            </button>
          </div>
          <Show when={answer()}>
            <pre class="mt-3 max-h-72 overflow-y-auto whitespace-pre-wrap rounded-lg border border-surface-600/60 bg-surface-900/60 p-3 font-sans text-xs leading-relaxed text-slate-300">
              {answer()}
            </pre>
          </Show>
          <p class="mt-3 text-[11px] text-slate-500">
            Prompts never leave the machine: they go to the Ollama instance you configured in
            Settings. Disabled by default.
          </p>
        </section>
      </div>
    </div>
  );
}
