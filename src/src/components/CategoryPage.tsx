import { For, Show, createMemo, type JSX } from "solid-js";
import { ModuleCard } from "./ModuleCard";
import { ScoreBar } from "./ScoreBar";
import { EmptyState } from "./EmptyState";
import { useApp } from "../lib/app";
import { useI18n } from "../lib/i18n";
import type { CategoryId } from "../lib/types";

/**
 * Every optimisation category looks the same: a score header, the apply bar and
 * one card per module. Category-specific extras (device tables, benchmark runs)
 * are passed as children and rendered above the module list.
 */
export function CategoryPage(props: { category: CategoryId; children?: JSX.Element }) {
  const app = useApp();
  const { t } = useI18n();

  const modules = createMemo(
    () => app.summary()?.modules.filter((module) => module.category === props.category) ?? [],
  );
  const categoryScore = createMemo(
    () => app.summary()?.score.categories.find((category) => category.category === props.category),
  );
  const findings = createMemo(() => modules().reduce((sum, module) => sum + module.findings.length, 0));

  return (
    <div class="space-y-5">
      <Show when={props.children}>{props.children}</Show>

      <section class="panel p-4">
        <div class="flex flex-wrap items-center gap-6">
          <div class="w-48">
            <ScoreBar
              score={categoryScore()?.score ?? 0}
              label={categoryScore()?.label ?? props.category}
              hint={`${modules().length} ${t("common.modules")} · ${findings()} findings`}
            />
          </div>
          <div class="flex flex-1 flex-wrap items-center justify-end gap-2">
            <button
              type="button"
              class="btn"
              disabled={app.busy() || app.selected().length === 0}
              onClick={() => app.runPreview()}
            >
              {t("action.preview")} ({app.selected().length})
            </button>
            <button
              type="button"
              class="btn btn-primary"
              disabled={app.busy() || app.selected().length === 0}
              onClick={() => app.apply()}
            >
              {t("action.applySelected")}
            </button>
            <button type="button" class="btn btn-ghost" onClick={() => app.selectSuggested(modules())}>
              Select suggested
            </button>
          </div>
        </div>
      </section>

      <Show
        when={modules().length > 0}
        fallback={<EmptyState loading={app.scanning()} message={app.scanning() ? t("common.loading") : t("common.empty")} />}
      >
        <div class="grid gap-3 xl:grid-cols-2">
          <For each={modules()}>{(module) => <ModuleCard module={module} />}</For>
        </div>
      </Show>
    </div>
  );
}
