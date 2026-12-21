import { For, Show, createMemo, createSignal, onMount } from "solid-js";
import { A } from "@solidjs/router";
import {
  AlertTriangle,
  ArrowUpRight,
  BatteryCharging,
  Cpu,
  Database,
  HardDrive,
  Loader2,
  Monitor,
  Thermometer,
} from "lucide-solid";
import { TopBar } from "../components/TopBar";
import { ScoreGauge } from "../components/ScoreGauge";
import { ScoreBar } from "../components/ScoreBar";
import { EmptyState } from "../components/EmptyState";
import { FindingList } from "../components/FindingList";
import { useApp } from "../lib/app";
import { useI18n } from "../lib/i18n";
import { humanBytes, humanDate, humanDuration } from "../lib/format";
import { api } from "../lib/api";
import type { CategoryId, ScanSummary } from "../lib/types";

const categoryRoutes: Partial<Record<CategoryId, string>> = {
  performance: "/performance",
  security: "/security",
  cleanliness: "/maintenance",
  network: "/network",
  storage: "/performance",
  power: "/hardware",
  drivers: "/drivers",
  desktop: "/desktop",
  software: "/software",
  hardware: "/hardware",
  maintenance: "/maintenance",
  migration: "/migration",
  gaming: "/gaming",
  benchmarks: "/benchmarks",
  ai: "/ai",
  integrations: "/software",
  virtualization: "/software",
};

export default function Dashboard() {
  const app = useApp();
  const { t } = useI18n();
  const [recent, setRecent] = createSignal<Array<{ id: string; module: string; at: string; files: number }>>([]);

  onMount(async () => {
    if (!app.summary()) await app.scan();
    try {
      const backups = await api.listBackups();
      setRecent(backups.slice(0, 4).map((backup) => ({
        id: backup.id,
        module: backup.module_id,
        at: backup.created_at,
        files: backup.files,
      })));
    } catch {
      /* the dashboard still works without the backup list */
    }
  });

  const summary = (): ScanSummary | null => app.summary();
  const hardware = () => summary()?.hardware ?? app.info()?.hardware;
  const distro = () => summary()?.distro ?? app.info()?.distro;
  const worstModules = createMemo(
    () =>
      [...(summary()?.modules ?? [])]
        .filter((module) => module.findings.length > 0)
        .sort((a, b) => a.score - b.score)
        .slice(0, 4),
  );
  const allFindings = createMemo(() => worstModules().flatMap((module) => module.findings).slice(0, 6));

  return (
    <div class="flex h-full flex-col">
      <TopBar title={t("dashboard.title")} subtitle={t("dashboard.subtitle")} />
      <div class="flex-1 space-y-5 overflow-y-auto p-6">
        <Show
          when={summary()}
          fallback={<EmptyState loading={app.scanning()} message={app.scanning() ? t("common.loading") : t("dashboard.subtitle")} />}
        >
          {(data) => (
            <>
              {/* Score + hardware headline */}
              <section class="grid gap-4 lg:grid-cols-3">
                <div class="panel flex items-center gap-5 p-5">
                  <ScoreGauge score={data().score.overall} grade={data().score.grade} />
                  <div class="min-w-0 space-y-1 text-xs text-slate-400">
                    <p class="text-sm font-semibold text-slate-200">{distro()?.name}</p>
                    <p class="font-mono text-[11px] text-slate-500">
                      {distro()?.desktop ?? "headless"} · {distro()?.init} · {distro()?.architecture}
                    </p>
                    <p class="pt-2">
                      <span class="text-slate-500">{t("common.modules")}: </span>
                      {data().modules.length}
                    </p>
                    <p>
                      <span class="text-slate-500">scan: </span>
                      {data().duration_ms} ms
                    </p>
                    <A href="/benchmarks" class="mt-2 inline-flex items-center gap-1 text-accent-300 hover:text-accent-200">
                      Measure the difference <ArrowUpRight size={12} />
                    </A>
                  </div>
                </div>

                <div class="panel p-5 lg:col-span-2">
                  <div class="flex items-center justify-between">
                    <h2 class="text-sm font-semibold text-slate-200">{t("dashboard.hardware")}</h2>
                    <A href="/hardware" class="text-[11px] text-accent-300 hover:text-accent-200">
                      details
                    </A>
                  </div>
                  <Show when={hardware()}>
                    {(system) => (
                      <div class="mt-3 grid grid-cols-2 gap-3 text-xs md:grid-cols-4">
                        <Stat icon={<Cpu size={14} />} label="CPU" value={system().cpu_model} hint={`${system().physical_cores}C / ${system().logical_cores}T`} />
                        <Stat icon={<Database size={14} />} label="RAM" value={`${system().ram_gib.toFixed(1)} GiB`} hint={`swap ${system().swap_gib.toFixed(1)} GiB`} />
                        <Stat icon={<HardDrive size={14} />} label="Disk" value={system().disks[0]?.model ?? "—"} hint={`${system().disks[0]?.size_gb ?? 0} GB · ${system().disks[0]?.kind ?? ""}`} />
                        <Stat icon={<Monitor size={14} />} label="GPU" value={system().gpu} hint={system().governor ?? "no governor"} />
                        <Stat icon={<Thermometer size={14} />} label="Hottest zone" value={formatTemp(system().hottest_c)} hint={`load ${system().load_average[0].toFixed(2)}`} />
                        <Stat icon={<BatteryCharging size={14} />} label="Battery" value={formatPercent(system().battery_percent)} hint={system().is_laptop ? "laptop" : "desktop"} />
                        <Stat label="Machine" value={`${system().vendor} ${system().product}`} hint={system().is_vm ? `VM: ${system().vm_kind ?? "unknown"}` : "bare metal"} />
                        <Stat label="Uptime" value={humanDuration(system().uptime_seconds)} hint={`${system().pci_devices} pci · ${system().usb_devices} usb`} />
                      </div>
                    )}
                  </Show>
                </div>
              </section>

              {/* Category breakdown */}
              <section class="grid gap-4 lg:grid-cols-3">
                <div class="panel lg:col-span-2">
                  <h2 class="panel-title">{t("dashboard.categories")}</h2>
                  <div class="grid gap-4 p-4 sm:grid-cols-2">
                    <For each={data().score.categories.filter((category) => category.weight > 0)}>
                      {(category) => (
                        <div class="space-y-1">
                          <A href={categoryRoutes[category.category] ?? "/"} class="block hover:opacity-90">
                            <ScoreBar score={category.score} label={category.label} hint={`${category.modules} modules`} />
                          </A>
                        </div>
                      )}
                    </For>
                  </div>
                </div>

                <div class="panel">
                  <h2 class="panel-title">{t("dashboard.quick")}</h2>
                  <div class="flex flex-col gap-2 p-4">
                    <button type="button" class="btn" disabled={app.busy()} onClick={() => app.runPreview()}>
                      {t("action.preview")} ({app.selected().length})
                    </button>
                    <button
                      type="button"
                      class="btn btn-primary"
                      disabled={app.busy() || app.selected().length === 0}
                      onClick={() => app.apply()}
                    >
                      <Show when={app.busy()} fallback={t("action.applySelected")}>
                        <Loader2 size={14} class="animate-spin" /> {t("action.applySelected")}
                      </Show>
                    </button>
                    <Show when={app.preview()}>
                      {(preview) => (
                        <div class="rounded-lg border border-surface-600/70 bg-surface-900/60 p-3 text-[11px] text-slate-400">
                          <p class="font-semibold text-slate-300">
                            {preview().dry_run ? "Preview" : "Applied"}: {preview().modules.length} modules
                          </p>
                          <p class="mt-1">
                            {preview().modules.reduce((sum, module) => sum + module.result.changes.length, 0)} planned writes ·{" "}
                            {preview().backup_ids.length} backups
                          </p>
                          <Show when={preview().requires_reboot}>
                            <p class="mt-1 text-amber-300">{t("common.reboot")}</p>
                          </Show>
                        </div>
                      )}
                    </Show>
                    <Show when={app.info()?.suggested_profile}>
                      <p class="pt-1 text-[11px] text-slate-500">
                        Hardware suggests profile{" "}
                        <span class="font-mono text-accent-300">{app.info()?.suggested_profile}</span>
                      </p>
                    </Show>
                  </div>
                </div>
              </section>

              {/* Issues + recent activity */}
              <section class="grid gap-4 lg:grid-cols-3">
                <div class="panel lg:col-span-2">
                  <h2 class="panel-title">
                    {t("dashboard.issues")}
                    <span class="badge border-rose-500/40 bg-rose-500/10 text-rose-300">
                      <AlertTriangle size={11} /> {allFindings().length}
                    </span>
                  </h2>
                  <FindingList findings={allFindings()} explain={app.info()?.dry_run ?? true} />
                </div>
                <div class="panel">
                  <h2 class="panel-title">{t("dashboard.recent")}</h2>
                  <ul class="divide-y divide-surface-600/50">
                    <For each={recent()} fallback={<li class="px-4 py-6 text-sm text-slate-500">{t("common.empty")}</li>}>
                      {(entry) => (
                        <li class="px-4 py-3 text-xs">
                          <div class="flex items-center justify-between">
                            <span class="font-mono text-accent-300">{entry.module}</span>
                            <span class="text-slate-500">{humanDate(entry.at)}</span>
                          </div>
                          <p class="mt-1 text-slate-500">
                            {entry.files} files · {humanBytes(entry.files * 4096)}
                          </p>
                          <p class="truncate font-mono text-[10px] text-slate-600">{entry.id}</p>
                        </li>
                      )}
                    </For>
                  </ul>
                </div>
              </section>
            </>
          )}
        </Show>
      </div>
    </div>
  );
}

function formatTemp(celsius: number | null): string {
  return celsius === null ? "—" : `${celsius.toFixed(1)} °C`;
}

function formatPercent(value: number | null): string {
  return value === null ? "mains" : `${value} %`;
}

function Stat(props: { icon?: import("solid-js").JSX.Element; label: string; value: string; hint?: string }) {
  return (
    <div class="rounded-lg border border-surface-600/60 bg-surface-900/40 p-3">
      <p class="flex items-center gap-1 text-[10px] uppercase tracking-wider text-slate-500">
        {props.icon} {props.label}
      </p>
      <p class="mt-1 truncate text-xs font-medium text-slate-200" title={props.value}>
        {props.value}
      </p>
      <Show when={props.hint}>
        <p class="truncate text-[10px] text-slate-500">{props.hint}</p>
      </Show>
    </div>
  );
}
