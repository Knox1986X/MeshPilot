import { For, Show, createMemo, createSignal, onMount } from "solid-js";
import { HardDrive, Loader2, Sparkles, Trash2 } from "lucide-solid";
import { TopBar } from "../components/TopBar";
import { EmptyState } from "../components/EmptyState";
import { CategoryPage } from "../components/CategoryPage";
import { useApp } from "../lib/app";
import { useI18n } from "../lib/i18n";
import { api, errorMessage } from "../lib/api";
import { humanBytes } from "../lib/format";
import type { CleanupTarget } from "../lib/types";

export default function Maintenance() {
  const app = useApp();
  const { t } = useI18n();
  const [targets, setTargets] = createSignal<CleanupTarget[]>([]);
  const [loading, setLoading] = createSignal(true);
  const [cleaning, setCleaning] = createSignal(false);

  const total = createMemo(() => targets().reduce((sum, target) => sum + target.bytes, 0));

  const load = async () => {
    setLoading(true);
    try {
      setTargets(await api.reclaimableSpace());
    } catch (error) {
      app.toast("error", errorMessage(error));
    } finally {
      setLoading(false);
    }
  };

  onMount(async () => {
    await load();
    if (!app.summary()) await app.scan();
  });

  const clean = async () => {
    setCleaning(true);
    try {
      const messages = await api.cleanSystem(false);
      messages.forEach((message) => app.toast("success", message));
      await load();
      await app.scan();
    } catch (error) {
      app.toast("error", errorMessage(error));
    } finally {
      setCleaning(false);
    }
  };

  return (
    <div class="flex h-full flex-col">
      <TopBar title={t("maintenance.title")} subtitle="Reclaim disk space, keep packages current and fix the five things that actually break.">
        <button type="button" class="btn" onClick={load} disabled={loading()}>
          <Loader2 size={14} class={loading() ? "animate-spin" : ""} /> measure
        </button>
      </TopBar>

      <div class="flex-1 space-y-5 overflow-y-auto p-6">
        <section class="panel">
          <h2 class="panel-title">
            <span class="flex items-center gap-2">
              <HardDrive size={14} class="text-accent-300" /> {t("maintenance.reclaimable")}
            </span>
            <span class="font-mono text-accent-300">{humanBytes(total())}</span>
          </h2>
          <Show
            when={targets().length > 0}
            fallback={<EmptyState loading={loading()} message={loading() ? t("common.loading") : t("common.empty")} />}
          >
            <ul class="divide-y divide-surface-600/50">
              <For each={targets()}>
                {(target) => (
                  <li class="flex items-center gap-3 px-4 py-3 text-xs">
                    <div class="min-w-0 flex-1">
                      <p class="font-medium text-slate-200">{target.label}</p>
                      <p class="text-slate-500">{target.detail}</p>
                    </div>
                    <Show when={!target.safe}>
                      <span class="badge border-amber-500/40 bg-amber-500/10 text-amber-300">review</span>
                    </Show>
                    <span class="w-20 text-right font-mono text-slate-300">{humanBytes(target.bytes)}</span>
                  </li>
                )}
              </For>
            </ul>
            <div class="flex items-center justify-between gap-3 border-t border-surface-600/50 px-4 py-3">
              <p class="text-[11px] text-slate-500">
                Only entries marked safe are removed automatically. Old kernels are never purged.
              </p>
              <button type="button" class="btn btn-primary" disabled={cleaning()} onClick={clean}>
                <Show when={cleaning()} fallback={<Trash2 size={14} />}>
                  <Loader2 size={14} class="animate-spin" />
                </Show>
                {t("action.clean")}
              </button>
            </div>
          </Show>
        </section>

        <CategoryPage category="maintenance" />

        <section class="panel p-4">
          <h2 class="flex items-center gap-2 text-sm font-semibold text-slate-200">
            <Sparkles size={14} class="text-accent-300" /> Self-healing
          </h2>
          <p class="mt-1 text-[11px] text-slate-500">
            TuxForge keeps a baseline of load, RAM and temperature while the machine is healthy. When
            something drifts it reports the deviation instead of guessing.
          </p>
        </section>
      </div>
    </div>
  );
}
