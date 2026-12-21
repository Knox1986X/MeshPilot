import { For, Show, createMemo, createSignal, onMount } from "solid-js";
import { Download, Loader2, RefreshCw, TriangleAlert } from "lucide-solid";
import { TopBar } from "../components/TopBar";
import { EmptyState } from "../components/EmptyState";
import { RiskBadge } from "../components/Badge";
import { useApp } from "../lib/app";
import { useI18n } from "../lib/i18n";
import { api, errorMessage } from "../lib/api";
import type { DeviceView } from "../lib/types";

const statusTone: Record<string, string> = {
  optimal: "text-emerald-400",
  suboptimal: "text-amber-300",
  missing: "text-rose-400",
  unknown: "text-slate-500",
};

export default function Drivers() {
  const app = useApp();
  const { t } = useI18n();
  const [devices, setDevices] = createSignal<DeviceView[]>([]);
  const [loading, setLoading] = createSignal(true);
  const [working, setWorking] = createSignal(false);

  const load = async () => {
    setLoading(true);
    try {
      setDevices(await api.scanDevices());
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

  const attention = createMemo(() => devices().filter((device) => device.needs_attention));

  const installAll = async () => {
    setWorking(true);
    try {
      const messages = await api.installRecommended(true);
      messages.forEach((message) => app.toast("info", message));
      await load();
      await app.scan();
    } catch (error) {
      app.toast("error", errorMessage(error));
    } finally {
      setWorking(false);
    }
  };

  return (
    <div class="flex h-full flex-col">
      <TopBar title={t("drivers.title")} subtitle={t("drivers.subtitle")}>
        <button type="button" class="btn" onClick={load} disabled={loading()}>
          <RefreshCw size={14} class={loading() ? "animate-spin" : ""} /> {t("action.rescan")}
        </button>
      </TopBar>

      <div class="flex-1 overflow-y-auto p-6">
        <div class="space-y-5">
          <section class="panel p-4">
            <div class="flex flex-wrap items-center justify-between gap-3">
              <p class="text-sm text-slate-300">
                <span class="font-mono text-accent-300">{devices().length}</span> devices ·{" "}
                <span class="font-mono text-amber-300">{attention().length}</span> {t("drivers.attention")}
              </p>
              <div class="flex gap-2">
                <button type="button" class="btn" disabled={working()} onClick={installAll}>
                  <Show when={working()} fallback={<Download size={14} />}>
                    <Loader2 size={14} class="animate-spin" />
                  </Show>
                  {t("drivers.installAll")}
                </button>
                <button type="button" class="btn btn-primary" disabled={app.busy() || app.selected().length === 0} onClick={() => app.apply()}>
                  {t("action.applySelected")}
                </button>
              </div>
            </div>
            <p class="mt-2 text-[11px] text-slate-500">
              Driver installs are dry-run by default in this build — nothing is written until you
              confirm in the real app. Every install creates a backup first.
            </p>
          </section>

          <Show
            when={devices().length > 0}
            fallback={<EmptyState loading={loading()} message={loading() ? t("common.loading") : t("common.empty")} />}
          >
            <div class="panel overflow-hidden">
              <table class="w-full text-left text-xs">
                <thead class="border-b border-surface-600/70 text-[10px] uppercase tracking-wider text-slate-500">
                  <tr>
                    <th class="px-4 py-2 font-medium">Device</th>
                    <th class="px-3 py-2 font-medium">Bus</th>
                    <th class="px-3 py-2 font-medium">{t("common.current")}</th>
                    <th class="px-3 py-2 font-medium">{t("common.recommended")}</th>
                    <th class="px-3 py-2 font-medium">Status</th>
                    <th class="px-3 py-2" />
                  </tr>
                </thead>
                <tbody class="divide-y divide-surface-600/50">
                  <For each={devices()}>
                    {(device) => (
                      <tr class="align-top hover:bg-surface-700/30">
                        <td class="px-4 py-3">
                          <p class="font-medium text-slate-200">
                            {device.vendor} {device.name}
                          </p>
                          <p class="font-mono text-[10px] text-slate-500">
                            {device.address} · {device.pci_id}
                          </p>
                          <Show when={device.notes}>
                            <p class="mt-1 max-w-md text-[11px] text-slate-500">{device.notes}</p>
                          </Show>
                        </td>
                        <td class="px-3 py-3 font-mono text-slate-400">{device.bus}</td>
                        <td class="px-3 py-3 font-mono text-slate-300">{device.current_driver ?? "—"}</td>
                        <td class="px-3 py-3 font-mono text-accent-300">{device.recommended_driver ?? "—"}</td>
                        <td class={`px-3 py-3 font-semibold ${statusTone[device.status]}`}>
                          <span class="inline-flex items-center gap-1">
                            <Show when={device.needs_attention}>
                              <TriangleAlert size={12} />
                            </Show>
                            {device.status}
                          </span>
                        </td>
                        <td class="px-3 py-3 text-right">
                          <Show when={device.needs_attention && device.recommended_driver}>
                            <button
                              type="button"
                              class="btn btn-ghost text-[11px]"
                              onClick={async () => {
                                try {
                                  const messages = await api.installDriver(device.key, true);
                                  messages.forEach((message) => app.toast("info", message));
                                } catch (error) {
                                  app.toast("error", errorMessage(error));
                                }
                              }}
                            >
                              {t("action.install")}
                            </button>
                          </Show>
                        </td>
                      </tr>
                    )}
                  </For>
                </tbody>
              </table>
            </div>
          </Show>

          <section class="panel p-4">
            <h2 class="text-sm font-semibold text-slate-200">Driver modules</h2>
            <p class="mt-1 text-[11px] text-slate-500">
              These run the same scan → apply → rollback cycle as every other module.
            </p>
            <div class="mt-3 flex flex-wrap gap-2">
              <For each={(app.summary()?.modules ?? []).filter((module) => module.category === "drivers")}>
                {(module) => (
                  <button
                    type="button"
                    class="rounded-lg border border-surface-600 px-3 py-2 text-left text-xs hover:border-accent-500/50"
                    classList={{ "border-accent-500/50 bg-accent-500/5": app.selected().includes(module.id) }}
                    onClick={() => app.toggleSelected(module.id)}
                  >
                    <span class="flex items-center gap-2 font-medium text-slate-200">
                      {module.name}
                      <RiskBadge risk={module.risk} />
                    </span>
                    <span class="text-[11px] text-slate-500">{module.details.driver ?? module.description}</span>
                  </button>
                )}
              </For>
            </div>
          </section>
        </div>
      </div>
    </div>
  );
}
