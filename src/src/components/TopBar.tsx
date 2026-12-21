import { Show } from "solid-js";
import { Languages, Loader2, RefreshCw, ShieldCheck } from "lucide-solid";
import { useApp } from "../lib/app";
import { useI18n } from "../lib/i18n";

export function TopBar(props: { title: string; subtitle?: string; children?: import("solid-js").JSX.Element }) {
  const app = useApp();
  const { t, lang, setLang } = useI18n();
  const info = () => app.info();

  return (
    <header class="flex flex-wrap items-center gap-3 border-b border-surface-600/70 bg-surface-800/40 px-6 py-4">
      <div class="min-w-0 flex-1">
        <h1 class="truncate text-lg font-semibold text-white">{props.title}</h1>
        <p class="truncate text-xs text-slate-500">{props.subtitle}</p>
      </div>

      <div class="flex items-center gap-2">
        {props.children}
        <Show when={info()}>
          {(system) => (
            <div class="hidden items-center gap-2 rounded-lg border border-surface-600/70 px-3 py-1.5 text-[11px] text-slate-400 lg:flex">
              <ShieldCheck size={13} class="text-accent-300" />
              <span class="font-mono">{system().distro.name}</span>
              <span class="text-slate-600">·</span>
              <span class="font-mono">{system().distro.kernel}</span>
              <Show when={!system().is_root}>
                <span class="rounded bg-amber-500/10 px-1.5 text-amber-300">not root</span>
              </Show>
            </div>
          )}
        </Show>

        <button
          type="button"
          class="btn btn-ghost"
          onClick={() => setLang(lang() === "en" ? "ru" : "en")}
          title={t("settings.language")}
        >
          <Languages size={15} />
          {lang().toUpperCase()}
        </button>

        <button type="button" class="btn btn-primary" disabled={app.scanning()} onClick={() => app.scan()}>
          <Show when={app.scanning()} fallback={<RefreshCw size={15} />}>
            <Loader2 size={15} class="animate-spin" />
          </Show>
          {app.scanning() ? t("action.scanning") : t("action.scan")}
        </button>
      </div>
    </header>
  );
}
