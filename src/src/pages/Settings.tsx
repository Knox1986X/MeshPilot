import { For, Show, createSignal, onMount } from "solid-js";
import { Loader2, RotateCcw, Save, Trash2 } from "lucide-solid";
import { TopBar } from "../components/TopBar";
import { useApp } from "../lib/app";
import { useI18n, type Lang } from "../lib/i18n";
import { useTheme, type Theme } from "../lib/theme";
import { api, errorMessage } from "../lib/api";
import { humanDate } from "../lib/format";
import type { BackupInfo, Settings as SettingsPayload } from "../lib/types";

const themes: Array<{ id: Theme; label: string }> = [
  { id: "dark", label: "Dark" },
  { id: "light", label: "Light" },
  { id: "system", label: "System" },
];

export default function Settings() {
  const app = useApp();
  const { t, lang, setLang } = useI18n();
  const { theme, setTheme } = useTheme();
  const [settings, setSettings] = createSignal<SettingsPayload | null>(null);
  const [backups, setBackups] = createSignal<BackupInfo[]>([]);
  const [log, setLog] = createSignal("");
  const [saving, setSaving] = createSignal(false);

  onMount(async () => {
    try {
      const loaded = await api.settings();
      setSettings(loaded);
      setBackups(await api.listBackups());
      if (lang() !== (loaded.config.language as Lang | null)) {
        const detected = loaded.config.language === "ru" ? "ru" : loaded.config.language === "en" ? "en" : lang();
        setLang(detected as Lang);
      }
      const tail = await api.logTail(120).catch(() => "");
      setLog(tail);
    } catch (error) {
      app.toast("error", errorMessage(error));
    }
  });

  const update = <K extends keyof SettingsPayload["config"]>(key: K, value: SettingsPayload["config"][K]) =>
    setSettings((current) => (current ? { ...current, config: { ...current.config, [key]: value } } : current));

  const save = async () => {
    const current = settings();
    if (!current) return;
    setSaving(true);
    try {
      const saved = await api.saveSettings({ ...current.config, language: lang(), theme: theme() });
      setSettings(saved);
      app.toast("success", `Saved to ${saved.user_path ?? saved.system_path}`);
      await app.refreshInfo();
    } catch (error) {
      app.toast("error", errorMessage(error));
    } finally {
      setSaving(false);
    }
  };

  const reset = async () => {
    try {
      const defaults = await api.resetSettings();
      setSettings(defaults);
      app.toast("info", "Configuration reset");
    } catch (error) {
      app.toast("error", errorMessage(error));
    }
  };

  return (
    <div class="flex h-full flex-col">
      <TopBar title={t("settings.title")} subtitle="Everything TuxForge does is configurable — and reversible.">
        <button type="button" class="btn" onClick={reset}>
          <RotateCcw size={14} /> reset
        </button>
        <button type="button" class="btn btn-primary" disabled={saving()} onClick={save}>
          <Show when={saving()} fallback={<Save size={14} />}>
            <Loader2 size={14} class="animate-spin" />
          </Show>
          {t("action.save")}
        </button>
      </TopBar>

      <div class="flex-1 space-y-5 overflow-y-auto p-6">
        <div class="grid gap-5 lg:grid-cols-2">
          <section class="panel">
            <h2 class="panel-title">{t("settings.language")}</h2>
            <div class="flex gap-2 p-4">
              <For each={[{ id: "en" as Lang, label: "English" }, { id: "ru" as Lang, label: "Русский" }]}>
                {(option) => (
                  <button
                    type="button"
                    class="btn"
                    classList={{ "border-accent-500/60 bg-accent-500/10 text-accent-200": lang() === option.id }}
                    onClick={() => setLang(option.id)}
                  >
                    {option.label}
                  </button>
                )}
              </For>
            </div>
            <p class="border-t border-surface-600/50 px-4 py-2 text-[11px] text-slate-500">
              Detected from $LANG on first start.
            </p>
          </section>

          <section class="panel">
            <h2 class="panel-title">{t("settings.theme")}</h2>
            <div class="flex gap-2 p-4">
              <For each={themes}>
                {(option) => (
                  <button
                    type="button"
                    class="btn"
                    classList={{ "border-accent-500/60 bg-accent-500/10 text-accent-200": theme() === option.id }}
                    onClick={() => {
                      setTheme(option.id);
                      update("theme", option.id);
                    }}
                  >
                    {option.label}
                  </button>
                )}
              </For>
            </div>
            <p class="border-t border-surface-600/50 px-4 py-2 text-[11px] text-slate-500">
              Dark is the default; light follows the same palette.
            </p>
          </section>
        </div>

        <Show when={settings()}>
          {(current) => (
            <>
              <section class="panel">
                <h2 class="panel-title">Behaviour</h2>
                <div class="space-y-3 p-4 text-sm">
                  <label class="flex items-center justify-between gap-3">
                    <span>
                      <span class="block text-slate-200">{t("settings.profile")}</span>
                      <span class="block text-[11px] text-slate-500">Applied by `tuxforge apply` without arguments.</span>
                    </span>
                    <select
                      class="field w-44"
                      value={current().config.default_profile}
                      onChange={(event) => update("default_profile", event.currentTarget.value)}
                    >
                      <For each={["desktop", "laptop", "gaming", "server", "old_hardware", "privacy"]}>
                        {(profile) => <option value={profile}>{profile}</option>}
                      </For>
                    </select>
                  </label>

                  <Toggle
                    label={t("settings.dryRun")}
                    hint="Scan and preview, never write, until you turn this off."
                    checked={current().config.dry_run_default}
                    onChange={(value) => update("dry_run_default", value)}
                  />
                  <Toggle
                    label={t("settings.explain")}
                    hint="Adds a one-sentence “why” to every change."
                    checked={current().config.explain}
                    onChange={(value) => update("explain", value)}
                  />
                  <Toggle
                    label="Automatic backups"
                    hint="Snapshot every file before writing it. Disabling this is not recommended."
                    checked={current().config.auto_backup}
                    onChange={(value) => update("auto_backup", value)}
                  />

                  <label class="flex items-center justify-between gap-3">
                    <span>
                      <span class="block text-slate-200">Backups kept</span>
                      <span class="block text-[11px] text-slate-500">Oldest are pruned after a successful apply.</span>
                    </span>
                    <input
                      type="number"
                      min={1}
                      max={200}
                      class="field w-24 text-right"
                      value={current().config.backup_retention}
                      onInput={(event) => update("backup_retention", Number(event.currentTarget.value))}
                    />
                  </label>
                </div>
              </section>

              <section class="panel">
                <h2 class="panel-title">
                  <span>{t("settings.ai")}</span>
                  <span class="text-[11px] font-normal text-slate-500">{current().config.ai.endpoint}</span>
                </h2>
                <div class="space-y-3 p-4 text-sm">
                  <Toggle
                    label="Enable local model"
                    hint="Calls the Ollama API on 127.0.0.1. Nothing is uploaded."
                    checked={current().config.ai.enabled}
                    onChange={(value) =>
                      setSettings((previous) =>
                        previous ? { ...previous, config: { ...previous.config, ai: { ...previous.config.ai, enabled: value } } } : previous,
                      )
                    }
                  />
                  <div class="grid gap-3 sm:grid-cols-2">
                    <label class="block">
                      <span class="mb-1 block text-[11px] uppercase tracking-wider text-slate-500">Endpoint</span>
                      <input
                        class="field font-mono text-xs"
                        value={current().config.ai.endpoint}
                        onInput={(event) =>
                          setSettings((previous) =>
                            previous
                              ? { ...previous, config: { ...previous.config, ai: { ...previous.config.ai, endpoint: event.currentTarget.value } } }
                              : previous,
                          )
                        }
                      />
                    </label>
                    <label class="block">
                      <span class="mb-1 block text-[11px] uppercase tracking-wider text-slate-500">Model</span>
                      <input
                        class="field font-mono text-xs"
                        value={current().config.ai.model}
                        onInput={(event) =>
                          setSettings((previous) =>
                            previous
                              ? { ...previous, config: { ...previous.config, ai: { ...previous.config.ai, model: event.currentTarget.value } } }
                              : previous,
                          )
                        }
                      />
                    </label>
                  </div>
                </div>
              </section>

              <section class="panel">
                <h2 class="panel-title">
                  {t("settings.backups")}
                  <button
                    type="button"
                    class="btn btn-ghost text-[11px]"
                    onClick={async () => {
                      try {
                        const removed = await api.pruneBackups();
                        app.toast("info", `${removed} old backups removed`);
                        setBackups(await api.listBackups());
                      } catch (error) {
                        app.toast("error", errorMessage(error));
                      }
                    }}
                  >
                    <Trash2 size={12} /> prune
                  </button>
                </h2>
                <ul class="divide-y divide-surface-600/50">
                  <For each={backups()} fallback={<li class="px-4 py-4 text-xs text-slate-500">{t("common.empty")}</li>}>
                    {(backup) => (
                      <li class="flex items-center gap-3 px-4 py-2.5 text-xs">
                        <span class="font-mono text-accent-300">{backup.module_id}</span>
                        <span class="flex-1 truncate text-slate-500">{backup.modified_paths.join(", ")}</span>
                        <span class="text-slate-500">{backup.files} files</span>
                        <span class="w-36 text-right text-slate-600">{humanDate(backup.created_at)}</span>
                        <button
                          type="button"
                          class="btn btn-ghost text-[11px]"
                          onClick={async () => {
                            try {
                              await api.rollback(backup.id);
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
              </section>
            </>
          )}
        </Show>

        <section class="panel">
          <h2 class="panel-title">
            {t("settings.logs")}
            <span class="font-mono text-[11px] font-normal text-slate-500">/var/log/tuxforge.log</span>
          </h2>
          <pre class="max-h-56 overflow-auto whitespace-pre-wrap px-4 py-3 font-mono text-[11px] leading-relaxed text-slate-400">
            {log() || t("common.empty")}
          </pre>
        </section>

        <p class="text-center text-[11px] text-slate-600">{t("settings.caution")}</p>
      </div>
    </div>
  );
}

function Toggle(props: { label: string; hint: string; checked: boolean; onChange: (value: boolean) => void }) {
  return (
    <label class="flex cursor-pointer items-center justify-between gap-3">
      <span>
        <span class="block text-slate-200">{props.label}</span>
        <span class="block text-[11px] text-slate-500">{props.hint}</span>
      </span>
      <button
        type="button"
        role="switch"
        aria-checked={props.checked}
        class="relative h-6 w-11 shrink-0 rounded-full border transition"
        classList={{
          "border-accent-500 bg-accent-500/30": props.checked,
          "border-surface-600 bg-surface-700": !props.checked,
        }}
        onClick={() => props.onChange(!props.checked)}
      >
        <span
          class="absolute top-0.5 h-4 w-4 rounded-full transition-all"
          classList={{
            "left-6 bg-accent-300": props.checked,
            "left-0.5 bg-slate-400": !props.checked,
          }}
        />
      </button>
    </label>
  );
}
