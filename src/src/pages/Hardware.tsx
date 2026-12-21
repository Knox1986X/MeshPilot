import { For, Show, createMemo, onMount } from "solid-js";
import { BatteryCharging, Cpu, Fan, HardDrive, Monitor, Thermometer, Usb } from "lucide-solid";
import { TopBar } from "../components/TopBar";
import { CategoryPage } from "../components/CategoryPage";
import { ScoreBar } from "../components/ScoreBar";
import { EmptyState } from "../components/EmptyState";
import { useApp } from "../lib/app";
import { useI18n } from "../lib/i18n";

export default function Hardware() {
  const app = useApp();
  const { t } = useI18n();

  onMount(() => {
    if (!app.summary()) void app.scan();
  });

  const hardware = createMemo(() => app.summary()?.hardware ?? app.info()?.hardware);
  const thermal = createMemo(() => app.module("thermal"));

  return (
    <div class="flex h-full flex-col">
      <TopBar title={t("hardware.title")} subtitle="What the machine actually is — and how hot, how fast and how full it runs." />
      <div class="flex-1 space-y-5 overflow-y-auto p-6">
        <Show
          when={hardware()}
          fallback={<EmptyState loading={app.scanning()} message={app.scanning() ? t("common.loading") : t("common.empty")} />}
        >
          {(system) => (
            <div class="grid gap-4 lg:grid-cols-2">
              <section class="panel">
                <h2 class="panel-title">
                  <span class="flex items-center gap-2">
                    <Cpu size={14} class="text-accent-300" /> Processor
                  </span>
                </h2>
                <dl class="space-y-2 p-4 text-xs">
                  <Row label="Model" value={system().cpu_model} />
                  <Row label="Cores / threads" value={`${system().physical_cores} / ${system().logical_cores}`} />
                  <Row label="Max frequency" value={`${system().max_mhz} MHz`} />
                  <Row label="Governor" value={system().governor ?? "—"} warning={system().governor === "powersave"} />
                  <Row label="Load average" value={system().load_average.map((value) => value.toFixed(2)).join(" / ")} />
                  <Row label="Uptime" value={`${Math.round(system().uptime_seconds / 3600)} h`} />
                </dl>
              </section>

              <section class="panel">
                <h2 class="panel-title">
                  <span class="flex items-center gap-2">
                    <HardDrive size={14} class="text-accent-300" /> Storage
                  </span>
                </h2>
                <ul class="divide-y divide-surface-600/50">
                  <For each={system().disks} fallback={<li class="px-4 py-4 text-xs text-slate-500">No block devices detected.</li>}>
                    {(disk) => (
                      <li class="flex items-center gap-3 px-4 py-3 text-xs">
                        <span class="font-mono text-slate-300">{disk.name}</span>
                        <span class="flex-1 truncate text-slate-500">{disk.model}</span>
                        <span class="badge border-surface-600 bg-surface-700/40 text-slate-300">{disk.kind}</span>
                        <span class="w-20 text-right font-mono">{disk.size_gb} GB</span>
                      </li>
                    )}
                  </For>
                </ul>
                <div class="space-y-2 border-t border-surface-600/50 p-4 text-xs">
                  <Row label="Memory" value={`${system().ram_gib.toFixed(1)} GiB`} />
                  <Row label="Swap" value={`${system().swap_gib.toFixed(1)} GiB`} hint={`${system().zram_devices} zram devices`} />
                  <Show when={system().zram_devices === 0}>
                    <p class="text-[11px] text-amber-300">zram is not configured — enable it in Performance.</p>
                  </Show>
                </div>
              </section>

              <section class="panel">
                <h2 class="panel-title">
                  <span class="flex items-center gap-2">
                    <Monitor size={14} class="text-accent-300" /> Graphics
                  </span>
                </h2>
                <div class="space-y-2 p-4 text-xs">
                  <Row label="GPU" value={system().gpu} />
                  <Row label="PCI devices" value={String(system().pci_devices)} />
                  <Row label="USB devices" value={String(system().usb_devices)} />
                  <Row label="Machine" value={`${system().vendor} ${system().product}`} />
                </div>
              </section>

              <section class="panel">
                <h2 class="panel-title">
                  <span class="flex items-center gap-2">
                    <Thermometer size={14} class="text-accent-300" /> Thermal & battery
                  </span>
                </h2>
                <div class="space-y-3 p-4 text-xs">
                  <Show when={system().hottest_c}>
                    {(temp) => (
                      <div>
                        <ScoreBar
                          score={Math.max(0, Math.min(100, Math.round(100 - (temp() - 40) * 2)))}
                          label="Thermal headroom"
                          hint={`hottest zone ${temp().toFixed(1)} °C`}
                        />
                      </div>
                    )}
                  </Show>
                  <Row
                    label="Battery"
                    value={system().battery_percent ? `${system().battery_percent} %` : "mains power"}
                    hint={system().is_laptop ? "laptop" : "desktop / no battery"}
                  />
                  <Show when={thermal()}>
                    {(module) => (
                      <div class="flex flex-wrap gap-2 border-t border-surface-600/50 pt-2">
                        <For each={Object.entries(module().details)}>
                          {([key, value]) => (
                            <span class="rounded border border-surface-600 bg-surface-900/60 px-2 py-0.5 font-mono text-[10px] text-slate-400">
                              {key}: {value}
                            </span>
                          )}
                        </For>
                      </div>
                    )}
                  </Show>
                  <div class="flex items-center gap-2 text-[11px] text-slate-500">
                    <Fan size={12} /> {system().is_vm ? "Virtual machine: thermal and power modules are skipped." : "Fan curves are read from the firmware, never overwritten."}
                  </div>
                  <div class="flex items-center gap-2 text-[11px] text-slate-500">
                    <BatteryCharging size={12} /> Charge threshold lives in the Power module.
                  </div>
                  <div class="flex items-center gap-2 text-[11px] text-slate-500">
                    <Usb size={12} /> USB autosuspend is opt-in: it breaks some audio interfaces.
                  </div>
                </div>
              </section>
            </div>
          )}
        </Show>

        <CategoryPage category="hardware" />
      </div>
    </div>
  );
}

function Row(props: { label: string; value: string; hint?: string; warning?: boolean }) {
  return (
    <div class="flex items-start justify-between gap-3">
      <dt class="shrink-0 text-slate-500">{props.label}</dt>
      <dd class="text-right">
        <span classList={{ "text-amber-300": props.warning, "text-slate-200": !props.warning }} class="font-mono text-[11px]">
          {props.value}
        </span>
        <Show when={props.hint}>
          <span class="block text-[10px] text-slate-600">{props.hint}</span>
        </Show>
      </dd>
    </div>
  );
}
