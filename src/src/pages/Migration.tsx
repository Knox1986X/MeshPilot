import { For, Show, createMemo, createSignal, onMount } from "solid-js";
import { ArrowDownToLine, ArrowUpFromLine, Camera, Loader2 } from "lucide-solid";
import { TopBar } from "../components/TopBar";
import { CategoryPage } from "../components/CategoryPage";
import { EmptyState } from "../components/EmptyState";
import { useApp } from "../lib/app";
import { useI18n } from "../lib/i18n";
import { api, errorMessage, isTauri } from "../lib/api";
import { humanDate } from "../lib/format";
import type { Snapshot } from "../lib/types";

export default function Migration() {
  const app = useApp();
  const { t } = useI18n();
  const [snapshots, setSnapshots] = createSignal<Snapshot[]>([]);
  const [loading, setLoading] = createSignal(true);
  const [working, setWorking] = createSignal<string | null>(null);

  const load = async () => {
    setLoading(true);
    try {
      setSnapshots(await api.listSnapshots());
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

  const backupCount = createMemo(() => snapshots().reduce((sum, snapshot) => sum + snapshot.backups.length, 0));

  const exportMachine = async () => {
    setWorking("export");
    try {
      // Native save dialog in the app; a fixed name in the browser preview.
      let target = "tuxforge-machine.yaml";
      if (isTauri()) {
        const { save } = await import("@tauri-apps/plugin-dialog");
        const chosen = await save({
          defaultPath: "tuxforge-machine.yaml",
          filters: [{ name: "YAML", extensions: ["yaml", "yml"] }],
        });
        if (!chosen) {
          setWorking(null);
          return;
        }
        target = chosen;
      }
      const path = await api.exportMachine(target);
      app.toast("success", `Profile written to ${path}`);
      if (isTauri()) {
        const { revealItemInDir } = await import("@tauri-apps/plugin-opener");
        await revealItemInDir(path).catch(() => undefined);
      }
    } catch (error) {
      app.toast("error", errorMessage(error));
    } finally {
      setWorking(null);
    }
  };

  const importMachine = async () => {
    setWorking("import");
    try {
      let source = "tuxforge-machine.yaml";
      if (isTauri()) {
        const { open } = await import("@tauri-apps/plugin-dialog");
        const chosen = await open({
          multiple: false,
          filters: [{ name: "YAML", extensions: ["yaml", "yml"] }],
        });
        if (typeof chosen !== "string") {
          setWorking(null);
          return;
        }
        source = chosen;
      }
      const bundle = await api.importMachine(source);
      app.toast("info", `Profile for ${String(bundle.hostname ?? "another machine")} imported — review before applying`);
    } catch (error) {
      app.toast("error", errorMessage(error));
    } finally {
      setWorking(null);
    }
  };

  const createSnapshot = async () => {
    setWorking("snapshot");
    try {
      const created = await api.createSnapshot(`snapshot-${new Date().toISOString().slice(0, 10)}`);
      created.forEach((path) => app.toast("success", path));
      await load();
    } catch (error) {
      app.toast("error", errorMessage(error));
    } finally {
      setWorking(null);
    }
  };

  return (
    <div class="flex h-full flex-col">
      <TopBar title={t("migration.title")} subtitle="Move settings between machines, or roll the whole system back to a known-good moment." />
      <div class="flex-1 space-y-5 overflow-y-auto p-6">
        <section class="grid gap-3 md:grid-cols-3">
          <button type="button" class="panel p-4 text-left transition hover:border-accent-500/50" onClick={exportMachine}>
            <p class="flex items-center gap-2 text-sm font-medium text-slate-200">
              <Show when={working() === "export"} fallback={<ArrowUpFromLine size={15} class="text-accent-300" />}>
                <Loader2 size={15} class="animate-spin text-accent-300" />
              </Show>
              {t("migration.export")}
            </p>
            <p class="mt-1 text-[11px] text-slate-500">
              Hardware, packages and module choices as a portable YAML file.
            </p>
          </button>
          <button type="button" class="panel p-4 text-left transition hover:border-accent-500/50" onClick={importMachine}>
            <p class="flex items-center gap-2 text-sm font-medium text-slate-200">
              <Show when={working() === "import"} fallback={<ArrowDownToLine size={15} class="text-accent-300" />}>
                <Loader2 size={15} class="animate-spin text-accent-300" />
              </Show>
              {t("migration.import")}
            </p>
            <p class="mt-1 text-[11px] text-slate-500">
              Read a bundle from another machine. Imports are advisory: nothing is applied.
            </p>
          </button>
          <button type="button" class="panel p-4 text-left transition hover:border-accent-500/50" onClick={createSnapshot}>
            <p class="flex items-center gap-2 text-sm font-medium text-slate-200">
              <Show when={working() === "snapshot"} fallback={<Camera size={15} class="text-accent-300" />}>
                <Loader2 size={15} class="animate-spin text-accent-300" />
              </Show>
              Create restore point
            </p>
            <p class="mt-1 text-[11px] text-slate-500">{backupCount()} backups grouped into a named snapshot.</p>
          </button>
        </section>

        <section class="panel">
          <h2 class="panel-title">{t("migration.snapshots")}</h2>
          <Show
            when={snapshots().length > 0}
            fallback={<EmptyState loading={loading()} message={loading() ? t("common.loading") : t("common.empty")} />}
          >
            <ul class="divide-y divide-surface-600/50">
              <For each={snapshots()}>
                {(snapshot) => (
                  <li class="flex items-center gap-3 px-4 py-3 text-xs">
                    <div class="min-w-0 flex-1">
                      <p class="font-medium text-slate-200">{snapshot.name}</p>
                      <p class="truncate text-slate-500">{snapshot.description}</p>
                    </div>
                    <span class="font-mono text-slate-400">{snapshot.backups.length} backups</span>
                    <span class="w-36 text-right text-slate-500">{humanDate(snapshot.created_at)}</span>
                    <button
                      type="button"
                      class="btn btn-ghost text-[11px]"
                      onClick={async () => {
                        try {
                          await api.rollback(snapshot.backups[0] ?? snapshot.name);
                          app.toast("success", t("toast.rolledBack"));
                        } catch (error) {
                          app.toast("error", errorMessage(error));
                        }
                      }}
                    >
                      {t("action.rollback")}
                    </button>
                  </li>
                )}
              </For>
            </ul>
          </Show>
        </section>

        <CategoryPage category="migration" />
      </div>
    </div>
  );
}
