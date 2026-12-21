import { For, Show } from "solid-js";
import { Check, ShieldAlert, Terminal } from "lucide-solid";
import { RiskBadge, StatusBadge } from "./Badge";
import { ScoreBar } from "./ScoreBar";
import { useApp } from "../lib/app";
import { useI18n } from "../lib/i18n";
import type { ModuleScan } from "../lib/types";

/** One optimisation: score, findings, suggestions and the apply controls. */
export function ModuleCard(props: { module: ModuleScan; expanded?: boolean }) {
  const app = useApp();
  const { t } = useI18n();
  const checked = () => app.selected().includes(props.module.id);

  return (
    <article class="panel overflow-hidden">
      <header class="flex items-start gap-3 px-4 py-3">
        <Show when={props.module.can_apply}>
          <input
            type="checkbox"
            class="mt-1 h-4 w-4 accent-cyan-500"
            checked={checked()}
            onChange={() => app.toggleSelected(props.module.id)}
            aria-label={`select ${props.module.name}`}
          />
        </Show>
        <div class="min-w-0 flex-1">
          <div class="flex flex-wrap items-center gap-2">
            <h3 class="truncate text-sm font-semibold text-slate-100">{props.module.name}</h3>
            <StatusBadge status={props.module.status} />
            <RiskBadge risk={props.module.risk} />
            <Show when={!props.module.can_apply}>
              <span class="badge border-surface-600 bg-surface-700/40 text-slate-400">{t("common.readOnly")}</span>
            </Show>
            <Show when={props.module.error}>
              <span class="badge border-rose-500/40 bg-rose-500/10 text-rose-300">{props.module.error}</span>
            </Show>
          </div>
          <p class="mt-1 text-xs text-slate-500">{props.module.description}</p>
        </div>
        <div class="w-32 shrink-0">
          <ScoreBar score={props.module.score} compact />
        </div>
      </header>

      <Show when={props.expanded !== false}>
        <Show when={props.module.findings.length > 0}>
          <ul class="border-t border-surface-600/50 px-4 py-2">
            <For each={props.module.findings}>
              {(finding) => (
                <li class="flex items-start gap-2 py-1.5 text-xs">
                  <ShieldAlert
                    size={14}
                    class={
                      finding.severity === "critical"
                        ? "mt-0.5 text-rose-400"
                        : finding.severity === "warning"
                          ? "mt-0.5 text-amber-300"
                          : "mt-0.5 text-slate-500"
                    }
                  />
                  <div>
                    <p class="text-slate-300">{finding.title}</p>
                    <p class="font-mono text-[11px] text-slate-500">
                      {finding.current_value} → {finding.recommended_value}
                    </p>
                  </div>
                </li>
              )}
            </For>
          </ul>
        </Show>

        <Show when={Object.keys(props.module.details).length > 0}>
          <dl class="grid grid-cols-2 gap-x-4 gap-y-1 border-t border-surface-600/50 px-4 py-2 text-[11px] sm:grid-cols-3">
            <For each={Object.entries(props.module.details)}>
              {([key, value]) => (
                <div class="flex justify-between gap-2">
                  <dt class="truncate text-slate-500">{key}</dt>
                  <dd class="truncate font-mono text-slate-300">{value}</dd>
                </div>
              )}
            </For>
          </dl>
        </Show>

        <Show when={props.module.suggestions.length > 0}>
          <div class="border-t border-surface-600/50 px-4 py-2">
            <For each={props.module.suggestions}>
              {(suggestion) => (
                <div class="flex items-start gap-2 py-1 text-xs">
                  <Check size={14} class="mt-0.5 text-accent-300" />
                  <div>
                    <p class="text-slate-300">{suggestion.title}</p>
                    <p class="text-slate-500">{suggestion.description}</p>
                    <Show when={suggestion.command}>
                      <code class="mt-1 inline-flex items-center gap-1 rounded bg-surface-900/70 px-1.5 py-0.5 font-mono text-[11px] text-accent-200">
                        <Terminal size={10} /> {suggestion.command}
                      </code>
                    </Show>
                  </div>
                </div>
              )}
            </For>
          </div>
        </Show>
      </Show>
    </article>
  );
}
