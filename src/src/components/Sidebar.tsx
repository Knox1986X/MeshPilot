import { A, useLocation } from "@solidjs/router";
import { For, Show, type Component } from "solid-js";
import {
  ArrowRightLeft,
  Cpu,
  Gauge,
  Gamepad2,
  LayoutDashboard,
  Microchip,
  Monitor,
  Package,
  Settings,
  Shield,
  Sparkles,
  Timer,
  Wifi,
  Wrench,
  type LucideProps,
} from "lucide-solid";
import { useI18n, type MessageKey } from "../lib/i18n";
import { useApp } from "../lib/app";

interface NavItem {
  path: string;
  key: MessageKey;
  icon: Component<LucideProps>;
  group: "system" | "optimize" | "tools";
  category?: string;
}

const items: NavItem[] = [
  { path: "/", key: "nav.dashboard", icon: LayoutDashboard, group: "system" },
  { path: "/performance", key: "nav.performance", icon: Gauge, group: "optimize", category: "performance" },
  { path: "/drivers", key: "nav.drivers", icon: Cpu, group: "optimize", category: "drivers" },
  { path: "/network", key: "nav.network", icon: Wifi, group: "optimize", category: "network" },
  { path: "/security", key: "nav.security", icon: Shield, group: "optimize", category: "security" },
  { path: "/desktop", key: "nav.desktop", icon: Monitor, group: "optimize", category: "desktop" },
  { path: "/software", key: "nav.software", icon: Package, group: "optimize", category: "software" },
  { path: "/hardware", key: "nav.hardware", icon: Microchip, group: "optimize", category: "hardware" },
  { path: "/gaming", key: "nav.gaming", icon: Gamepad2, group: "optimize", category: "gaming" },
  { path: "/maintenance", key: "nav.maintenance", icon: Wrench, group: "tools", category: "maintenance" },
  { path: "/migration", key: "nav.migration", icon: ArrowRightLeft, group: "tools", category: "migration" },
  { path: "/benchmarks", key: "nav.benchmarks", icon: Timer, group: "tools", category: "benchmarks" },
  { path: "/ai", key: "nav.ai", icon: Sparkles, group: "tools", category: "ai" },
  { path: "/settings", key: "nav.settings", icon: Settings, group: "tools" },
];

const groupLabels: Record<NavItem["group"], string> = {
  system: "Overview",
  optimize: "Optimize",
  tools: "Tools",
};

export function Sidebar() {
  const { t } = useI18n();
  const app = useApp();
  const location = useLocation();

  const problemsFor = (category?: string) => {
    if (!category) return 0;
    return app
      .summary()
      ?.modules.filter((module) => module.category === category && module.status === "problem").length ?? 0;
  };

  return (
    <aside class="flex w-60 shrink-0 flex-col border-r border-surface-600/70 bg-surface-800/60">
      <div class="flex items-center gap-3 px-5 py-5">
        <div class="grid h-9 w-9 place-items-center rounded-lg bg-accent-500/15 text-accent-300 shadow-glow">
          <span class="font-mono text-sm font-bold">TF</span>
        </div>
        <div class="leading-tight">
          <p class="text-sm font-semibold text-white">{t("app.name")}</p>
          <p class="text-[11px] text-slate-500">{t("app.tagline")}</p>
        </div>
      </div>

      <nav class="flex-1 space-y-4 overflow-y-auto px-3 pb-4">
        <For each={["system", "optimize", "tools"] as const}>
          {(group) => (
            <div>
              <p class="px-2 pb-1 text-[10px] font-semibold uppercase tracking-[0.2em] text-slate-600">
                {groupLabels[group]}
              </p>
              <ul class="space-y-0.5">
                <For each={items.filter((item) => item.group === group)}>
                  {(item) => {
                    const Icon = item.icon;
                    const active = () => location.pathname === item.path;
                    const problems = () => problemsFor(item.category);
                    return (
                      <li>
                        <A
                          href={item.path}
                          class="group flex items-center gap-3 rounded-lg px-2.5 py-2 text-sm transition"
                          classList={{
                            "bg-accent-500/10 text-accent-200": active(),
                            "text-slate-400 hover:bg-surface-700/50 hover:text-slate-200": !active(),
                          }}
                        >
                          <Icon size={16} class={active() ? "text-accent-300" : "text-slate-500 group-hover:text-slate-300"} />
                          <span class="flex-1 truncate">{t(item.key)}</span>
                          <Show when={problems() > 0}>
                            <span class="rounded-full bg-rose-500/15 px-1.5 text-[10px] font-semibold text-rose-300">
                              {problems()}
                            </span>
                          </Show>
                        </A>
                      </li>
                    );
                  }}
                </For>
              </ul>
            </div>
          )}
        </For>
      </nav>

      <div class="border-t border-surface-600/70 px-4 py-3 text-[11px] text-slate-500">
        <Show
          when={app.isDemo()}
          fallback={<span class="text-emerald-400">● connected to the system</span>}
        >
          <span class="text-amber-300">● browser preview (simulated)</span>
        </Show>
      </div>
    </aside>
  );
}
