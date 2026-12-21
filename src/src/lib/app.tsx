/**
 * Application state: one scan shared by every page, plus the actions that mutate
 * the system. Pages read from here so navigating never re-scans.
 */

import { createContext, createSignal, useContext, type JSX } from "solid-js";
import { api, errorMessage, isTauri } from "./api";
import { pushToast } from "./toast";
import { useI18n, type MessageKey } from "./i18n";
import type { ApplySummary, ModuleScan, ScanSummary, SystemInfo } from "./types";

interface AppValue {
  info: () => SystemInfo | null;
  summary: () => ScanSummary | null;
  scanning: () => boolean;
  busy: () => boolean;
  selected: () => string[];
  preview: () => ApplySummary | null;
  refreshInfo: () => Promise<void>;
  scan: (modules?: string[]) => Promise<void>;
  module: (id: string) => ModuleScan | undefined;
  setPreview: (summary: ApplySummary | null) => void;
  toggleSelected: (id: string) => void;
  clearSelected: () => void;
  selectSuggested: (modules: ModuleScan[]) => void;
  runPreview: (modules?: string[]) => Promise<void>;
  apply: (modules?: string[], dryRun?: boolean) => Promise<ApplySummary | null>;
  toast: (kind: "success" | "error" | "info", message: string) => void;
  isDemo: () => boolean;
}

const AppContext = createContext<AppValue>();

export function AppProvider(props: { children: JSX.Element }) {
  const { t } = useI18n();
  const [info, setInfo] = createSignal<SystemInfo | null>(null);
  const [summary, setSummary] = createSignal<ScanSummary | null>(null);
  const [scanning, setScanning] = createSignal(false);
  const [busy, setBusy] = createSignal(false);
  const [selected, setSelected] = createSignal<string[]>([]);
  const [preview, setPreview] = createSignal<ApplySummary | null>(null);

  const toast = (kind: "success" | "error" | "info", message: string) => pushToast(kind, message);

  const refreshInfo = async () => {
    try {
      setInfo(await api.systemInfo());
    } catch (error) {
      toast("error", errorMessage(error));
    }
  };

  let scanInFlight = false;
  const scan = async (modules?: string[]) => {
    // Layout, Dashboard and a category page can all mount at once; one scan is
    // enough and running four would freeze the window on slower machines.
    if (scanInFlight) return;
    scanInFlight = true;
    setScanning(true);
    try {
      const result = await api.scanAll(modules);
      setSummary(result);
      if (!info()) await refreshInfo();
      toast("success", `${t("toast.scanDone")} · ${result.score.overall}/100`);
    } catch (error) {
      toast("error", errorMessage(error));
    } finally {
      scanInFlight = false;
      setScanning(false);
    }
  };

  const module = (id: string) => summary()?.modules.find((entry) => entry.id === id);

  const toggleSelected = (id: string) =>
    setSelected((current) =>
      current.includes(id) ? current.filter((entry) => entry !== id) : [...current, id],
    );

  const clearSelected = () => setSelected([]);

  const selectSuggested = (modules: ModuleScan[]) =>
    setSelected(modules.filter((entry) => entry.can_apply && entry.findings.length > 0).map((entry) => entry.id));

  const runPreview = async (modules?: string[]) => {
    const ids = modules ?? selected();
    if (ids.length === 0) return;
    setBusy(true);
    try {
      const result = await api.preview(ids);
      setPreview(result);
      toast("info", t("toast.preview"));
    } catch (error) {
      toast("error", errorMessage(error));
    } finally {
      setBusy(false);
    }
  };

  const apply = async (modules?: string[], dryRun = false) => {
    const ids = modules ?? selected();
    if (ids.length === 0) {
      toast("info", isTauri() ? "Nothing selected" : t("toast.demo"));
      return null;
    }
    // A real apply always asks first — same promise as the CLI's --yes prompt.
    if (
      !dryRun &&
      !window.confirm(
        `Apply ${ids.length} change set(s) to this system? Every file is backed up first and can be rolled back.`,
      )
    ) {
      return null;
    }
    setBusy(true);
    try {
      const result = await api.applyModules(ids, dryRun);
      toast(dryRun ? "info" : "success", dryRun ? t("toast.preview") : t("toast.applied"));
      setPreview(result);
      if (!dryRun) {
        clearSelected();
        await scan();
      }
      return result;
    } catch (error) {
      toast("error", errorMessage(error));
      return null;
    } finally {
      setBusy(false);
    }
  };

  return (
    <AppContext.Provider
      value={{
        info,
        summary,
        scanning,
        busy,
        selected,
        preview,
        refreshInfo,
        scan,
        module,
        setPreview,
        toggleSelected,
        clearSelected,
        selectSuggested,
        runPreview,
        apply,
        toast,
        isDemo: () => !isTauri(),
      }}
    >
      {props.children}
    </AppContext.Provider>
  );
}

export function useApp(): AppValue {
  const context = useContext(AppContext);
  if (!context) throw new Error("useApp must be used inside AppProvider");
  return context;
}

/** Translate a nav key by route. */
export const navKey = (path: string): MessageKey =>
  `nav.${path.replace("/", "") || "dashboard"}` as MessageKey;
