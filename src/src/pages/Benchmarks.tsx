import { For, Show, createMemo, createSignal, onMount } from "solid-js";
import { Loader2, Play, TrendingDown, TrendingUp } from "lucide-solid";
import { TopBar } from "../components/TopBar";
import { CategoryPage } from "../components/CategoryPage";
import { EmptyState } from "../components/EmptyState";
import { HistoryChart } from "../components/HistoryChart";
import { useApp } from "../lib/app";
import { useI18n } from "../lib/i18n";
import { api, errorMessage } from "../lib/api";
import { humanDate } from "../lib/format";
import type { BenchmarkReport, BenchmarkSummary } from "../lib/types";

const kinds = [
  { id: "cpu", label: "CPU" },
  { id: "memory", label: "Memory" },
  { id: "disk", label: "Disk" },
  { id: "boot_time", label: "Boot" },
  { id: "app_launch", label: "App launch" },
  { id: "power", label: "Power draw" },
];

export default function Benchmarks() {
  const app = useApp();
  const { t } = useI18n();
  const [kind, setKind] = createSignal("cpu");
  const [running, setRunning] = createSignal(false);
  const [summary, setSummary] = createSignal<BenchmarkSummary | null>(null);
  const [history, setHistory] = createSignal<BenchmarkReport[]>([]);
  const [loadingHistory, setLoadingHistory] = createSignal(true);

  const loadHistory = async (which: string) => {
    setLoadingHistory(true);
    try {
      setHistory(await api.benchmarkHistory(which));
    } catch {
      setHistory([]);
    } finally {
      setLoadingHistory(false);
    }
  };

  onMount(async () => {
    await loadHistory(kind());
    if (!app.summary()) await app.scan();
  });

  const run = async () => {
    setRunning(true);
    try {
      const result = await api.runBenchmark(kind(), "after");
      setSummary(result);
      app.toast("success", `${result.report.measurements.length} measurements recorded`);
      await loadHistory(kind());
    } catch (error) {
      app.toast("error", errorMessage(error));
    } finally {
      setRunning(false);
    }
  };

  const measurements = createMemo(() => {
    const report = summary()?.report ?? history()[history().length - 1];
    return report?.measurements ?? [];
  });

  const comparison = createMemo(() => summary()?.comparison ?? []);

  return (
    <div class="flex h-full flex-col">
      <TopBar title={t("benchmarks.title")} subtitle="Numbers, not vibes: measure before and after, and keep the history.">
        <button type="button" class="btn btn-primary" disabled={running()} onClick={run}>
          <Show when={running()} fallback={<Play size={14} />}>
            <Loader2 size={14} class="animate-spin" />
          </Show>
          {t("benchmarks.run")}
        </button>
      </TopBar>

      <div class="flex-1 space-y-5 overflow-y-auto p-6">
        <div class="flex flex-wrap gap-2">
          <For each={kinds}>
            {(entry) => (
              <button
                type="button"
                class="btn text-xs"
                classList={{
                  "border-accent-500/60 bg-accent-500/10 text-accent-200": kind() === entry.id,
                }}
                onClick={() => {
                  setKind(entry.id);
                  setSummary(null);
                  void loadHistory(entry.id);
                }}
              >
                {entry.label}
              </button>
            )}
          </For>
        </div>

        <section class="grid gap-4 lg:grid-cols-2">
          <div class="panel">
            <h2 class="panel-title">Latest measurements</h2>
            <Show
              when={measurements().length > 0}
              fallback={
                <EmptyState
                  loading={loadingHistory() || running()}
                  message={running() ? "Running…" : "No runs for this benchmark yet."}
                />
              }
            >
              <table class="w-full text-left text-xs">
                <tbody class="divide-y divide-surface-600/50">
                  <For each={measurements()}>
                    {(measurement) => (
                      <tr>
                        <td class="px-4 py-2 font-mono text-slate-300">{measurement.name}</td>
                        <td class="px-4 py-2 text-right font-mono text-slate-100">
                          {measurement.value.toFixed(1)}{" "}
                          <span class="text-[10px] text-slate-500">{measurement.unit}</span>
                        </td>
                        <td class="px-4 py-2 text-right text-[10px] text-slate-500">
                          {measurement.higher_is_better ? "higher is better" : "lower is better"}
                        </td>
                      </tr>
                    )}
                  </For>
                </tbody>
              </table>
            </Show>
          </div>

          <div class="panel">
            <h2 class="panel-title">{t("benchmarks.compare")}</h2>
            <Show
              when={comparison().length > 0}
              fallback={<EmptyState message="Run a second measurement to see the delta." />}
            >
              <ul class="divide-y divide-surface-600/50">
                <For each={comparison()}>
                  {([name, before, after, improvement]) => (
                    <li class="px-4 py-3 text-xs">
                      <div class="flex items-center justify-between">
                        <span class="font-mono text-slate-300">{name}</span>
                        <span
                          class="flex items-center gap-1 font-mono font-semibold"
                          classList={{
                            "text-emerald-400": (improvement ?? 0) >= 0,
                            "text-rose-400": (improvement ?? 0) < 0,
                          }}
                        >
                          <Show when={(improvement ?? 0) >= 0} fallback={<TrendingDown size={12} />}>
                            <TrendingUp size={12} />
                          </Show>
                          {improvement === null ? "—" : `${improvement.toFixed(1)} %`}
                        </span>
                      </div>
                      <div class="mt-1.5 flex items-center gap-2">
                        <Bar value={before} max={Math.max(before, after)} tone="bg-slate-600" />
                        <Bar value={after} max={Math.max(before, after)} tone="bg-accent-400" />
                        <span class="w-28 text-right font-mono text-[10px] text-slate-500">
                          {before.toFixed(1)} → {after.toFixed(1)}
                        </span>
                      </div>
                    </li>
                  )}
                </For>
              </ul>
            </Show>
          </div>
        </section>

        <section class="panel">
          <h2 class="panel-title">
            {t("benchmarks.history")}
            <span class="text-[11px] font-normal text-slate-500">{measurements()[0]?.name}</span>
          </h2>
          <Show when={history().length > 1 && measurements()[0]}>
            {(measurement) => (
              <div class="px-4 pt-4">
                <HistoryChart reports={history()} measurement={measurement().name} />
              </div>
            )}
          </Show>
          <Show
            when={history().length > 0}
            fallback={<EmptyState loading={loadingHistory()} message="No stored runs yet." />}
          >
            <ul class="divide-y divide-surface-600/50">
              <For each={[...history()].reverse()}>
                {(report) => (
                  <li class="flex flex-wrap items-center gap-3 px-4 py-3 text-xs">
                    <span class="badge border-surface-600 bg-surface-700/40 text-slate-300">{report.label}</span>
                    <span class="font-mono text-slate-300">{report.kind}</span>
                    <span class="text-slate-500">{report.machine}</span>
                    <span class="flex-1" />
                    <For each={report.measurements.slice(0, 2)}>
                      {(measurement) => (
                        <span class="font-mono text-[11px] text-slate-400">
                          {measurement.name.split(".").pop()}: {measurement.value.toFixed(1)} {measurement.unit}
                        </span>
                      )}
                    </For>
                    <span class="w-36 text-right text-slate-500">{humanDate(report.created_at)}</span>
                  </li>
                )}
              </For>
            </ul>
          </Show>
        </section>

        <CategoryPage category="benchmarks" />
      </div>
    </div>
  );
}

function Bar(props: { value: number; max: number; tone: string }) {
  const width = () => (props.max <= 0 ? 0 : Math.max(3, Math.round((props.value / props.max) * 100)));
  return (
    <div class="h-2 flex-1 overflow-hidden rounded-full bg-surface-700">
      <div class={`h-full rounded-full ${props.tone}`} style={{ width: `${width()}%` }} />
    </div>
  );
}
