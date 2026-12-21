/**
 * TypeScript mirrors of the Rust structs exposed over IPC.
 *
 * Serde uses snake_case on the wire (`RiskLevel` → `"low"`, `Category` →
 * `"performance"`), so tuples are typed as arrays and enums as string unions.
 */

export type CategoryId =
  | "performance"
  | "security"
  | "cleanliness"
  | "network"
  | "storage"
  | "power"
  | "drivers"
  | "desktop"
  | "software"
  | "hardware"
  | "maintenance"
  | "migration"
  | "gaming"
  | "benchmarks"
  | "ai"
  | "integrations"
  | "virtualization";

export type ModuleStatus = "optimal" | "can_improve" | "problem" | "unsupported";
export type Severity = "info" | "warning" | "critical";
export type RiskLevel = "safe" | "low" | "medium" | "high";
export type ChangeKind =
  | "file"
  | "sysctl"
  | "package"
  | "service"
  | "kernel"
  | "command"
  | "config";

export interface DistroSummary {
  id: string;
  name: string;
  base: string;
  version_id: string;
  codename: string;
  desktop: string | null;
  init: string;
  kernel: string;
  architecture: string;
  container: boolean;
}

export interface DiskSummary {
  name: string;
  model: string;
  size_gb: number;
  kind: string;
  rotational: boolean;
}

export interface HardwareSummary {
  cpu_model: string;
  logical_cores: number;
  physical_cores: number;
  max_mhz: number;
  governor: string | null;
  ram_gib: number;
  swap_gib: number;
  zram_devices: number;
  disks: DiskSummary[];
  gpu: string;
  is_laptop: boolean;
  is_vm: boolean;
  vm_kind: string | null;
  vendor: string;
  product: string;
  battery_percent: number | null;
  hottest_c: number | null;
  pci_devices: number;
  usb_devices: number;
  load_average: [number, number, number];
  uptime_seconds: number;
}

export interface SystemInfo {
  version: string;
  distro: DistroSummary;
  hardware: HardwareSummary;
  suggested_profile: string;
  is_root: boolean;
  dry_run: boolean;
  locale: string;
  theme: string;
}

export interface Finding {
  severity: Severity;
  title: string;
  description: string;
  current_value: string;
  recommended_value: string;
  explain?: string;
}

export interface Suggestion {
  id: string;
  title: string;
  description: string;
  command?: string;
  risk: RiskLevel;
}

export interface ModuleScan {
  id: string;
  name: string;
  description: string;
  category: CategoryId;
  risk: RiskLevel;
  status: ModuleStatus;
  score: number;
  findings: Finding[];
  suggestions: Suggestion[];
  details: Record<string, string>;
  can_apply: boolean;
  error: string | null;
  duration_ms: number;
}

export interface CategoryScore {
  category: CategoryId;
  label: string;
  icon: string;
  score: number;
  modules: number;
  weight: number;
  weakest_module?: string;
}

export interface SystemScore {
  overall: number;
  grade: string;
  categories: CategoryScore[];
  modules: number;
  computed_at: string;
}

export interface ScanSummary {
  modules: ModuleScan[];
  score: SystemScore;
  distro: DistroSummary;
  hardware: HardwareSummary;
  duration_ms: number;
  dry_run: boolean;
  critical: string[];
}

export interface ModuleInfo {
  id: string;
  name: string;
  description: string;
  category: CategoryId;
  risk: RiskLevel;
  requires_root: boolean;
  can_apply: boolean;
  compatible: boolean;
  supported_bases: string[];
  explanation: string;
}

export interface CategoryInfo {
  id: CategoryId;
  label: string;
  icon: string;
  weight: number;
  modules: number;
}

export interface AppliedChange {
  kind: ChangeKind;
  target: string;
  description: string;
  before?: string;
  after?: string;
}

export interface ApplyResult {
  changes: AppliedChange[];
  backup_id?: string;
  requires_reboot: boolean;
  messages: string[];
  dry_run: boolean;
}

export interface ModuleApply {
  id: string;
  name: string;
  category: CategoryId;
  result: ApplyResult;
  skipped: boolean;
  error: string | null;
}

export interface ApplySummary {
  modules: ModuleApply[];
  applied: number;
  skipped: number;
  failed: number;
  backup_ids: string[];
  requires_reboot: boolean;
  dry_run: boolean;
  duration_ms: number;
}

export interface ProfileInfo {
  name: string;
  description: string;
  modules: string[];
  builtin: boolean;
}

export interface BackupInfo {
  id: string;
  module_id: string;
  reason: string;
  created_at: string;
  files: number;
  modified_paths: string[];
}

export type DriverStatus = "optimal" | "suboptimal" | "missing" | "unknown";

export interface DeviceView {
  key: string;
  device_type: string;
  vendor: string;
  name: string;
  bus: string;
  address: string;
  pci_id: string;
  current_driver: string | null;
  recommended_driver: string | null;
  status: DriverStatus;
  needs_attention: boolean;
  packages: string[];
  notes: string | null;
}

export interface Measurement {
  name: string;
  value: number;
  unit: string;
  higher_is_better: boolean;
}

export interface BenchmarkReport {
  kind: string;
  created_at: string;
  label: string;
  measurements: Measurement[];
  machine: string;
  notes: string[];
}

export interface BenchmarkSummary {
  report: BenchmarkReport;
  comparison: Array<[string, number, number, number | null]>;
}

export interface CleanupTarget {
  id: string;
  label: string;
  bytes: number;
  detail: string;
  safe: boolean;
}

export interface Snapshot {
  name: string;
  created_at: string;
  backups: string[];
  description: string;
}

export interface AiStatus {
  enabled: boolean;
  reachable: boolean;
  endpoint: string;
  model: string;
  patterns: number;
}

export interface JournalMatch {
  title: string;
  advice: string;
  line: string;
}

export interface Settings {
  config: {
    language: string | null;
    theme: "dark" | "light" | "system";
    default_profile: string;
    dry_run_default: boolean;
    explain: boolean;
    auto_backup: boolean;
    backup_retention: number;
    benchmark_history: number;
    disabled_modules: string[];
    ai: { enabled: boolean; endpoint: string; model: string; timeout_secs: number };
  };
  user_path: string | null;
  system_path: string;
  defaults: Settings["config"];
}
