import { For, Show } from "solid-js";
import { ChevronRight } from "lucide-solid";
import { SeverityBadge } from "./Badge";
import type { Finding } from "../lib/types";
import { useI18n } from "../lib/i18n";

export function FindingList(props: { findings: Finding[]; explain?: boolean }) {
  const { t } = useI18n();
  return (
    <Show when={props.findings.length > 0} fallback={<p class="px-4 py-6 text-sm text-slate-500">{t("common.noFindings")}</p>}>
      <ul class="divide-y divide-surface-600/50">
        <For each={props.findings}>
          {(finding) => (
            <li class="px-4 py-3">
              <div class="flex items-start gap-3">
                <SeverityBadge severity={finding.severity} />
                <div class="min-w-0 flex-1">
                  <p class="text-sm font-medium text-slate-200">{finding.title}</p>
                  <p class="mt-0.5 text-xs text-slate-500">{finding.description}</p>
                  <div class="mt-2 flex flex-wrap items-center gap-2 font-mono text-[11px]">
                    <span class="rounded border border-surface-600 bg-surface-900/60 px-1.5 py-0.5 text-slate-400">
                      {finding.current_value}
                    </span>
                    <ChevronRight size={12} class="text-slate-600" />
                    <span class="rounded border border-accent-500/30 bg-accent-500/10 px-1.5 py-0.5 text-accent-200">
                      {finding.recommended_value}
                    </span>
                  </div>
                  <Show when={props.explain && finding.explain}>
                    <p class="mt-2 border-l-2 border-accent-500/40 pl-2 text-[11px] italic text-slate-500">
                      {finding.explain}
                    </p>
                  </Show>
                </div>
              </div>
            </li>
          )}
        </For>
      </ul>
    </Show>
  );
}
