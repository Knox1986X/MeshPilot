/**
 * The only place that knows how to reach Rust.
 *
 * In the Tauri webview every call goes through `invoke`; in a plain browser it
 * falls back to the fixture provider so the UI can be developed and reviewed
 * without a Linux backend. Components never branch on the environment.
 */

import { invoke as tauriInvoke } from "@tauri-apps/api/core";
import { demo } from "./demo";
import type {
  AiStatus,
  ApplySummary,
  BackupInfo,
  BenchmarkReport,
  BenchmarkSummary,
  CategoryInfo,
  CleanupTarget,
  DeviceView,
  JournalMatch,
  ModuleInfo,
  ModuleScan,
  ScanSummary,
  Settings,
  Snapshot,
  SystemInfo,
  SystemScore,
} from "./types";

export const isTauri = (): boolean =>
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

type DemoKey = keyof typeof demo;

function toSnakeCase(args?: Record<string, unknown>): Record<string, unknown> {
  if (!args) return {};
  const out: Record<string, unknown> = {};
  for (const [key, value] of Object.entries(args)) {
    out[key.replace(/[A-Z]/g, (letter) => `_${letter.toLowerCase()}`)] = value;
  }
  return out;
}

async function call<T>(command: DemoKey, args?: Record<string, unknown>): Promise<T> {
  if (isTauri()) {
    return tauriInvoke<T>(command, args);
  }
  const handler = demo[command] as unknown as ((a?: Record<string, unknown>) => T) | undefined;
  if (!handler) {
    throw new Error(`'${command}' is not available in the browser preview`);
  }
  // Simulate a little latency so loading states are visible and honest.
  await new Promise((resolve) => setTimeout(resolve, 120));
  // Tauri accepts camelCase arguments; the fixtures are written in Rust's
  // snake_case, so the same call works against either backend.
  return handler(toSnakeCase(args));
}

export const api = {
  version: () => call<string>("get_version"),
  systemInfo: () => call<SystemInfo>("get_system_info"),
  refreshSystem: () => call<SystemInfo>("refresh_system"),
  logTail: (lines = 200) => call<string>("log_tail", { lines }),

  listModules: () => call<ModuleInfo[]>("list_modules"),
  listCategories: () => call<CategoryInfo[]>("list_categories"),
  scanAll: (modules?: string[]) => call<ScanSummary>("scan_all", { modules }),
  scanModule: (id: string) => call<ModuleScan>("scan_module", { id }),
  systemScore: () => call<SystemScore>("system_score"),

  listProfiles: () => call<import("./types").ProfileInfo[]>("list_profiles"),
  preview: (modules: string[]) => call<ApplySummary>("preview", { modules }),
  applyModules: (modules: string[], dryRun: boolean, allowHighRisk = false) =>
    call<ApplySummary>("apply_modules", { modules, dryRun, allowHighRisk }),
  applyProfile: (name: string, dryRun: boolean) =>
    call<ApplySummary>("apply_profile", { name, dryRun }),

  listBackups: () => call<BackupInfo[]>("list_backups"),
  rollback: (target: string) => call<string[]>("rollback", { target }),
  pruneBackups: () => call<number>("prune_backups"),

  scanDevices: () => call<DeviceView[]>("scan_devices"),
  installRecommended: (dryRun: boolean) =>
    call<string[]>("install_recommended", { dryRun }),
  installDriver: (key: string, dryRun: boolean) =>
    call<string[]>("install_driver", { key, dryRun }),
  firmwareUpdates: () => call<unknown[]>("firmware_updates"),

  runBenchmark: (kind: string, label: string) =>
    call<BenchmarkSummary>("run_benchmark", { kind, label }),
  benchmarkHistory: (kind: string) => call<BenchmarkReport[]>("benchmark_history", { kind }),
  compareBenchmarks: (kind: string) =>
    call<Array<[string, number, number, number | null]>>("compare_benchmarks", { kind }),

  reclaimableSpace: () => call<CleanupTarget[]>("reclaimable_space"),
  cleanSystem: (dryRun: boolean) => call<string[]>("clean_system", { dryRun }),

  exportMachine: (path: string) => call<string>("export_machine", { path }),
  importMachine: (path: string) => call<Record<string, unknown>>("import_machine", { path }),
  listSnapshots: () => call<Snapshot[]>("list_snapshots"),
  createSnapshot: (name: string) => call<string[]>("create_snapshot", { name }),

  aiStatus: () => call<AiStatus>("ai_status"),
  aiAsk: (prompt: string) => call<string>("ai_ask", { prompt }),
  aiReport: () => call<JournalMatch[]>("ai_report"),

  settings: () => call<Settings>("get_settings"),
  saveSettings: (config: Settings["config"]) =>
    call<Settings>("save_settings", { config }),
  resetSettings: () => call<Settings>("reset_settings"),
};

/** Errors from Rust arrive as strings; this normalises anything else. */
export function errorMessage(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return JSON.stringify(error);
}
