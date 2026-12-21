/**
 * Fixture data for running the UI in a plain browser.
 *
 * The desktop app talks to Rust; `npm run dev` does not. Instead of shipping a
 * second, fake UI, every command in `api.ts` has a demo fallback here, so the
 * exact same components can be reviewed in a browser and in the app.
 *
 * The numbers are plausible for a 2021 ThinkPad running Ubuntu 24.04.
 */

import type {
  AiStatus,
  ApplySummary,
  BackupInfo,
  BenchmarkReport,
  BenchmarkSummary,
  CategoryId,
  CategoryScore,
  CleanupTarget,
  DeviceView,
  DistroSummary,
  HardwareSummary,
  JournalMatch,
  ModuleScan,
  ModuleStatus,
  ScanSummary,
  Settings,
  Snapshot,
  SystemInfo,
  SystemScore,
} from "./types";

const distro: DistroSummary = {
  id: "ubuntu",
  name: "Ubuntu 24.04 LTS",
  base: "debian",
  version_id: "24.04",
  codename: "noble",
  desktop: "GNOME",
  init: "systemd",
  kernel: "6.8.0-49-generic",
  architecture: "x86_64",
  container: false,
};

const hardware: HardwareSummary = {
  cpu_model: "AMD Ryzen 7 PRO 5850U",
  logical_cores: 16,
  physical_cores: 8,
  max_mhz: 4500,
  governor: "powersave",
  ram_gib: 15.5,
  swap_gib: 2.0,
  zram_devices: 0,
  disks: [
    { name: "nvme0n1", model: "Samsung SSD 980 PRO 1TB", size_gb: 1000, kind: "nvme", rotational: false },
  ],
  gpu: "AMD Radeon 580M (amdgpu)",
  is_laptop: true,
  is_vm: false,
  vm_kind: null,
  vendor: "LENOVO",
  product: "20Y1000BMX",
  battery_percent: 64,
  hottest_c: 52,
  pci_devices: 19,
  usb_devices: 6,
  load_average: [0.42, 0.55, 0.61],
  uptime_seconds: 268_400,
};

interface Seed {
  id: string;
  name: string;
  description: string;
  category: CategoryId;
  score: number;
  risk: ModuleScan["risk"];
  can_apply?: boolean;
  details?: Record<string, string>;
  findings?: ModuleScan["findings"];
  suggestions?: ModuleScan["suggestions"];
  error?: string;
}

const seeds: Seed[] = [
  {
    id: "kernel",
    name: "Kernel tuning",
    description: "swappiness, inotify watches, file descriptors and dirty page writeback.",
    category: "performance",
    score: 45,
    risk: "low",
    details: { "vm.swappiness": "60", "fs.inotify.max_user_watches": "8192" },
    findings: [
      {
        severity: "warning",
        title: "vm.swappiness is the conservative default",
        description: "The kernel swaps anonymous pages too eagerly, which is painful on NVMe.",
        current_value: "60",
        recommended_value: "10",
        explain: "Lowering swappiness keeps hot pages in RAM; on a 16 GiB machine the swap file is a safety net, not a working set.",
      },
      {
        severity: "info",
        title: "inotify watches are low",
        description: "IDEs and file syncers hit the limit and fall back to polling.",
        current_value: "8192",
        recommended_value: "524288",
      },
    ],
  },
  {
    id: "zram",
    name: "zram swap",
    description: "Compressed RAM swap so 16 GiB behaves like 24 GiB under load.",
    category: "performance",
    score: 30,
    risk: "low",
    details: { "zram devices": "0" },
    findings: [
      {
        severity: "warning",
        title: "zram is not configured",
        description: "Compressed swap in RAM cuts disk writes and keeps the desktop responsive.",
        current_value: "no zram",
        recommended_value: "zram0 = 50 % of RAM",
      },
    ],
  },
  {
    id: "cpu",
    name: "CPU governor",
    description: "Scaling governor, Energy Performance Preference and boost.",
    category: "performance",
    score: 55,
    risk: "medium",
    details: { governor: "powersave", driver: "amd-pstate-epp" },
    findings: [
      {
        severity: "warning",
        title: "CPU capped at its minimum frequency",
        description: "`powersave` with EPP=power keeps the Ryzen at 1.9 GHz all day.",
        current_value: "powersave / power",
        recommended_value: "schedutil / balanced",
      },
    ],
  },
  {
    id: "memory",
    name: "Memory tuning",
    description: "Overcommit policy, dirty ratios and vfs cache pressure.",
    category: "performance",
    score: 100,
    risk: "low",
    details: { "vm.vfs_cache_pressure": "100", "vm.dirty_ratio": "20" },
  },
  {
    id: "disk",
    name: "Disk & I/O scheduler",
    description: "Scheduler, read-ahead and TRIM for the NVMe drive.",
    category: "storage",
    score: 70,
    risk: "low",
    details: { scheduler: "mq-deadline", "fstrim.timer": "active" },
    findings: [
      {
        severity: "info",
        title: "mq-deadline is used on NVMe",
        description: "`none` lets the device reorder requests itself.",
        current_value: "mq-deadline",
        recommended_value: "none",
      },
    ],
  },
  {
    id: "boot",
    name: "Boot time",
    description: "systemd-analyze breakdown and slow units.",
    category: "performance",
    score: 62,
    risk: "safe",
    can_apply: false,
    details: { "firmware": "4.1 s", "loader": "1.8 s", "userspace": "9.4 s", total: "15.3 s" },
    findings: [
      {
        severity: "info",
        title: "NetworkManager-wait-online blocks boot",
        description: "It waits for a link that is not needed on a laptop with Wi-Fi.",
        current_value: "6.2 s",
        recommended_value: "disabled",
      },
    ],
  },
  {
    id: "gpu",
    name: "GPU drivers",
    description: "Kernel driver, Mesa version and firmware for the Radeon 580M.",
    category: "drivers",
    score: 92,
    risk: "low",
    details: { driver: "amdgpu", mesa: "24.0.5", vaapi: "enabled" },
  },
  {
    id: "cpu_driver",
    name: "CPU microcode",
    description: "amd64-microcode and the amd-pstate driver.",
    category: "drivers",
    score: 80,
    risk: "medium",
    details: { microcode: "3.20240710", "pstate driver": "amd-pstate-epp" },
  },
  {
    id: "firewall",
    name: "Firewall",
    description: "ufw rules, default policy and SSH exposure.",
    category: "security",
    score: 40,
    risk: "low",
    details: { ufw: "inactive", default: "allow (incoming)" },
    findings: [
      {
        severity: "critical",
        title: "The firewall is inactive",
        description: "Every listening port is reachable from the local network, including CUPS on 631.",
        current_value: "inactive",
        recommended_value: "active, deny incoming",
        explain: "TuxForge never closes port 22: enabling ufw keeps SSH open even when it was not in the rules before.",
      },
    ],
  },
  {
    id: "hardening",
    name: "Sysctl hardening",
    description: "ASLR, IP forwarding, ptrace and dmesg restrictions.",
    category: "security",
    score: 78,
    risk: "low",
    details: { "kernel.randomize_va_space": "2", "kernel.dmesg_restrict": "0" },
    findings: [
      {
        severity: "info",
        title: "dmesg is readable by unprivileged users",
        description: "Kernel addresses leak into unprivileged logs.",
        current_value: "0",
        recommended_value: "1",
      },
    ],
  },
  {
    id: "dns",
    name: "DNS",
    description: "Resolver, DNSSEC and latency to the configured providers.",
    category: "network",
    score: 88,
    risk: "low",
    details: { resolver: "systemd-resolved", latency: "14 ms" },
  },
  {
    id: "thermal",
    name: "Thermal profile",
    description: "Thermal zones, trip points and the cooling policy.",
    category: "hardware",
    score: 85,
    risk: "safe",
    can_apply: false,
    details: { hottest: "52.0 °C", trips: "5", policy: "step_wise" },
  },
  {
    id: "cleanup",
    name: "Cleanup",
    description: "Package cache, journal size and leftover kernels.",
    category: "cleanliness",
    score: 58,
    risk: "low",
    details: { "apt cache": "1.4 GB", journal: "612 MB", "old kernels": "1" },
    findings: [
      {
        severity: "info",
        title: "2.0 GB can be reclaimed",
        description: "Package cache and journal older than 14 days.",
        current_value: "2.0 GB",
        recommended_value: "0 B",
      },
    ],
  },
  {
    id: "updates",
    name: "System updates",
    description: "Pending upgrades, reboot-required flag and automatic security updates.",
    category: "maintenance",
    score: 74,
    risk: "low",
    details: { upgradable: "7", "unattended-upgrades": "active" },
    findings: [
      {
        severity: "warning",
        title: "5 security updates are pending",
        description: "Reboot not required yet.",
        current_value: "5",
        recommended_value: "0",
      },
    ],
  },
  {
    id: "power",
    name: "Power management",
    description: "TLP, charge threshold and Wi-Fi power saving.",
    category: "power",
    score: 35,
    risk: "medium",
    details: { tlp: "not installed", "charge threshold": "none" },
    findings: [
      {
        severity: "warning",
        title: "No charge threshold configured",
        description: "The battery is charged to 100 % every night, which shortens its life.",
        current_value: "100 %",
        recommended_value: "80 %",
      },
    ],
  },
  {
    id: "fonts",
    name: "Font rendering",
    description: "Hinting, subpixel order and the default UI font.",
    category: "desktop",
    score: 66,
    risk: "low",
    details: { hinting: "slight", antialias: "rgba", font: "DejaVu Sans" },
    findings: [
      {
        severity: "info",
        title: "DejaVu Sans is the UI font",
        description: "Inter renders more evenly at small sizes.",
        current_value: "DejaVu Sans",
        recommended_value: "Inter",
      },
    ],
  },
  {
    id: "devtools",
    name: "Developer toolchain",
    description: "git, compilers, containers and editor basics.",
    category: "software",
    score: 60,
    risk: "low",
    details: { git: "installed", docker: "missing", build_tools: "installed" },
    suggestions: [
      {
        id: "install-docker",
        title: "Install Docker",
        description: "Containerised builds without changing the host toolchain.",
        command: "tuxforge apply --module docker",
        risk: "low",
      },
    ],
  },
  {
    id: "docker",
    name: "Docker",
    description: "Packages, daemon log rotation and the docker group.",
    category: "virtualization",
    score: 50,
    risk: "medium",
    details: { installed: "no" },
  },
  {
    id: "kdeconnect",
    name: "Phone integration",
    description: "KDE Connect and mDNS discovery for notifications and file transfer.",
    category: "integrations",
    score: 40,
    risk: "low",
    details: { kdeconnect: "not installed", avahi: "masked" },
  },
  {
    id: "dotfiles",
    name: "Dotfiles backup",
    description: "Bare git repository for shell and application configuration.",
    category: "migration",
    score: 25,
    risk: "low",
    details: { repository: "none" },
    findings: [
      {
        severity: "info",
        title: "No dotfiles repository",
        description: "A machine reinstall would lose every shell tweak.",
        current_value: "none",
        recommended_value: "~/.dotfiles",
      },
    ],
  },
  {
    id: "ai_diagnostics",
    name: "Log diagnostics",
    description: "Kernel errors explained, optionally by a local Ollama model.",
    category: "ai",
    score: 100,
    risk: "safe",
    details: { "journal lines": "184", ollama: "not available" },
  },
  {
    id: "bench_cpu",
    name: "CPU benchmark",
    description: "Single- and multi-thread throughput, for before/after comparison.",
    category: "benchmarks",
    score: 100,
    risk: "safe",
    can_apply: false,
    details: { "single-thread": "1284 ops/s", "multi-thread": "9312 ops/s" },
  },
  {
    id: "gaming",
    name: "Gaming stack",
    description: "Mesa Vulkan, GameMode, MangoHud and controller support.",
    category: "gaming",
    score: 48,
    risk: "low",
    details: { gamemode: "missing", mangohud: "missing", vulkan: "1.3" },
    suggestions: [
      {
        id: "gaming-stack",
        title: "Install GameMode and MangoHud",
        description: "CPU governor switching per game and an in-game overlay.",
        command: "tuxforge apply --profile gaming",
        risk: "low",
      },
    ],
  },
];

function statusFor(score: number, findings: ModuleScan["findings"] | undefined): ModuleStatus {
  if (findings?.some((finding) => finding.severity === "critical")) return "problem";
  if (score >= 90) return "optimal";
  if (score >= 60) return "can_improve";
  return "problem";
}

const modules: ModuleScan[] = seeds.map((seed) => ({
  findings: seed.findings ?? [],
  suggestions: seed.suggestions ?? [],
  details: seed.details ?? {},
  risk: seed.risk,
  can_apply: seed.can_apply ?? true,
  error: seed.error ?? null,
  duration_ms: 12 + (seed.id.length % 9) * 7,
  status: statusFor(seed.score, seed.findings),
  score: seed.score,
  category: seed.category,
  description: seed.description,
  name: seed.name,
  id: seed.id,
}));

const categories: CategoryScore[] = [
  { category: "performance", label: "Performance", icon: "gauge", score: 54, modules: 5, weight: 1.5, weakest_module: "zram" },
  { category: "security", label: "Security", icon: "shield", score: 59, modules: 2, weight: 1.5, weakest_module: "firewall" },
  { category: "cleanliness", label: "Cleanliness", icon: "broom", score: 58, modules: 1, weight: 1.0, weakest_module: "cleanup" },
  { category: "network", label: "Network", icon: "wifi", score: 88, modules: 1, weight: 1.0 },
  { category: "storage", label: "Storage", icon: "hard-drive", score: 70, modules: 1, weight: 1.0 },
  { category: "power", label: "Power", icon: "battery-charging", score: 35, modules: 1, weight: 0.8 },
  { category: "drivers", label: "Drivers", icon: "cpu", score: 86, modules: 2, weight: 1.2 },
  { category: "desktop", label: "Desktop", icon: "monitor", score: 66, modules: 1, weight: 0.5 },
  { category: "software", label: "Software", icon: "package", score: 60, modules: 1, weight: 0.5 },
  { category: "hardware", label: "Hardware", icon: "microchip", score: 85, modules: 1, weight: 0.7 },
  { category: "maintenance", label: "Maintenance", icon: "wrench", score: 74, modules: 1, weight: 0.8 },
  { category: "migration", label: "Migration", icon: "arrow-right-left", score: 25, modules: 1, weight: 0 },
  { category: "gaming", label: "Gaming", icon: "gamepad-2", score: 48, modules: 1, weight: 0 },
  { category: "benchmarks", label: "Benchmarks", icon: "timer", score: 100, modules: 1, weight: 0 },
  { category: "ai", label: "AI", icon: "sparkles", score: 100, modules: 1, weight: 0 },
  { category: "integrations", label: "Integrations", icon: "plug", score: 40, modules: 1, weight: 0 },
  { category: "virtualization", label: "Virtualization", icon: "box", score: 50, modules: 1, weight: 0 },
];

const score = (): SystemScore => {
  const weighted = categories.filter((category) => category.weight > 0);
  const total = weighted.reduce((sum, category) => sum + category.weight, 0);
  const overall = Math.round(
    weighted.reduce((sum, category) => sum + category.score * category.weight, 0) / total,
  );
  return {
    overall,
    grade: overall >= 80 ? "B+" : overall >= 70 ? "B" : "C+",
    categories: categories.map((category) => ({ ...category })),
    modules: modules.length,
    computed_at: new Date().toISOString(),
  };
};

export const demo = {
  get_version: () => "0.3.0",

  get_system_info: (): SystemInfo => ({
    version: "0.3.0",
    distro,
    hardware,
    suggested_profile: "laptop",
    is_root: false,
    dry_run: true,
    locale: "en",
    theme: "dark",
  }),

  refresh_system: (): SystemInfo => demo.get_system_info(),

  list_modules: () =>
    modules.map((module) => ({
      id: module.id,
      name: module.name,
      description: module.description,
      category: module.category,
      risk: module.risk,
      requires_root: module.can_apply,
      can_apply: module.can_apply,
      compatible: true,
      supported_bases: ["debian", "fedora", "arch", "suse"],
      explanation: "",
    })),

  list_categories: () =>
    categories.map((category) => ({
      id: category.category,
      label: category.label,
      icon: category.icon,
      weight: category.weight,
      modules: category.modules,
    })),

  scan_all: (): ScanSummary => ({
    modules: modules.map((module) => ({ ...module })),
    score: score(),
    distro,
    hardware,
    duration_ms: 842,
    dry_run: true,
    critical: ["Firewall: The firewall is inactive"],
  }),

  scan_module: (args: { id: string }) => {
    const found = modules.find((module) => module.id === args.id);
    if (!found) throw new Error(`unknown module '${args.id}'`);
    return { ...found };
  },

  system_score: () => score(),

  list_profiles: () => [
    {
      name: "desktop",
      description: "Balanced desktop: zram, schedutil, BBR, fonts and a dev toolchain.",
      modules: ["kernel", "zram", "cpu", "memory", "fonts", "devtools", "updates"],
      builtin: true,
    },
    {
      name: "laptop",
      description: "Battery first: TLP, charge threshold, powersave and USB autosuspend.",
      modules: ["kernel", "zram", "power", "thermal", "cpu", "dns"],
      builtin: true,
    },
    {
      name: "gaming",
      description: "Frame pacing: performance governor, GameMode, MangoHud, Vulkan and shader cache.",
      modules: ["cpu", "gpu", "gaming", "zram", "memory"],
      builtin: true,
    },
    {
      name: "server",
      description: "Headless: no desktop tweaks, conservative sysctl, firewall and unattended upgrades.",
      modules: ["kernel", "network", "firewall", "updates", "hardening"],
      builtin: true,
    },
  ],

  preview: (args: { modules: string[] }) => demo.apply_modules({ modules: args.modules, dry_run: true }),

  apply_modules: (args: { modules: string[]; dry_run?: boolean }): ApplySummary => {
    const dry_run = args.dry_run ?? true;
    const applied = args.modules.map((id) => {
      const module = modules.find((candidate) => candidate.id === id);
      return {
        id,
        name: module?.name ?? id,
        category: module?.category ?? "maintenance",
        skipped: false,
        error: null,
        result: {
          dry_run,
          requires_reboot: id === "gpu" || id === "kernel",
          backup_id: `bk-${id}-${Math.random().toString(16).slice(2, 8)}`,
          messages: dry_run ? ["would write 1 file", "backup taken before writing"] : ["1 file written"],
          changes: [
            {
              kind: "file" as const,
              target: `/etc/sysctl.d/90-tuxforge-${id}.conf`,
              description: `${module?.name ?? id} configuration`,
              before: "default",
              after: "tuned for this machine",
            },
          ],
        },
      };
    });
    return {
      modules: applied,
      applied: dry_run ? 0 : applied.length,
      skipped: 0,
      failed: 0,
      backup_ids: applied.map((entry) => entry.result.backup_id),
      requires_reboot: applied.some((entry) => entry.result.requires_reboot),
      dry_run,
      duration_ms: 420,
    };
  },

  apply_profile: (args: { name: string; dry_run?: boolean }) => {
    const profile = demo.list_profiles().find((candidate) => candidate.name === args.name);
    return demo.apply_modules({ modules: profile?.modules ?? [], dry_run: args.dry_run });
  },

  list_backups: (): BackupInfo[] => [
    {
      id: "bk-20261221-101502-a1b2c3",
      module_id: "kernel",
      reason: "kernel sysctl preset",
      created_at: "2026-12-21T10:15:02Z",
      files: 2,
      modified_paths: ["/etc/sysctl.d/90-tuxforge-kernel.conf", "/etc/sysctl.d/99-tuxforge-zram.conf"],
    },
    {
      id: "bk-20261220-221144-d4e5f6",
      module_id: "power",
      reason: "TLP profile",
      created_at: "2026-12-20T22:11:44Z",
      files: 2,
      modified_paths: ["/etc/tlp.d/99-tuxforge.conf", "/etc/modprobe.d/tuxforge.conf"],
    },
  ],

  rollback: () => ["/etc/sysctl.d/90-tuxforge-kernel.conf"],

  prune_backups: () => 3,

  scan_devices: (): DeviceView[] => [
    {
      key: "pci:1002:1638",
      device_type: "gpu",
      vendor: "AMD",
      name: "Radeon 580M",
      bus: "pci",
      address: "0000:05:00.0",
      pci_id: "1002:1638",
      current_driver: "amdgpu",
      recommended_driver: "amdgpu",
      status: "optimal",
      needs_attention: false,
      packages: [],
      notes: "Mesa 24.0.5 + linux-firmware. VA-API works for hardware video.",
    },
    {
      key: "pci:10ec:c822",
      device_type: "wifi",
      vendor: "Realtek",
      name: "RTL8822CE 802.11ac PCIe",
      bus: "pci",
      address: "0000:03:00.0",
      pci_id: "10ec:c822",
      current_driver: "rtw88_8822ce",
      recommended_driver: "rtw88",
      status: "suboptimal",
      needs_attention: true,
      packages: ["firmware-realtek"],
      notes: "The in-kernel rtw88 driver is fine for 802.11ac; bluetooth needs rtw88_8822ce anyway.",
    },
    {
      key: "pci:1e0f:0001",
      device_type: "storage",
      vendor: "Samsung",
      name: "NVMe SSD 980 PRO",
      bus: "pci",
      address: "0000:01:00.0",
      pci_id: "1e0f:0001",
      current_driver: "nvme",
      recommended_driver: "nvme",
      status: "optimal",
      needs_attention: false,
      packages: [],
      notes: null,
    },
    {
      key: "usb:046d:c52b",
      device_type: "other",
      vendor: "Logitech",
      name: "Unifying Receiver",
      bus: "usb",
      address: "1-3",
      pci_id: "046d:c52b",
      current_driver: "usbhid",
      recommended_driver: null,
      status: "unknown",
      needs_attention: false,
      packages: [],
      notes: null,
    },
  ],

  install_recommended: () => ["firmware-realtek: installed (dry run)", "reboot required to load the firmware"],
  install_driver: () => ["firmware-realtek: already installed"],
  firmware_updates: () => [],

  run_benchmark: (args: { kind?: string }): BenchmarkSummary => {
    const kind = args.kind ?? "cpu";
    const measurements =
      kind === "cpu"
        ? [
            { name: "cpu.single_thread", value: 1284.5, unit: "ops/s", higher_is_better: true },
            { name: "cpu.multi_thread", value: 9312.0, unit: "ops/s", higher_is_better: true },
          ]
        : kind === "memory"
          ? [
              { name: "memory.copy", value: 11.4, unit: "GiB/s", higher_is_better: true },
              { name: "memory.latency", value: 68.0, unit: "ns", higher_is_better: false },
            ]
          : [{ name: "disk.sequential_read", value: 3120.0, unit: "MiB/s", higher_is_better: true }];
    return {
      report: {
        kind,
        created_at: new Date().toISOString(),
        label: "after",
        measurements,
        machine: hardware.cpu_model,
        notes: [],
      },
      comparison: measurements.map((measurement) => [
        measurement.name,
        measurement.value * 0.86,
        measurement.value,
        measurement.higher_is_better ? 16.3 : -5.1,
      ]),
    };
  },

  benchmark_history: (): BenchmarkReport[] => [
    {
      kind: "cpu",
      created_at: "2026-12-18T09:12:00Z",
      label: "before",
      measurements: [
        { name: "cpu.single_thread", value: 1104.0, unit: "ops/s", higher_is_better: true },
        { name: "cpu.multi_thread", value: 8010.0, unit: "ops/s", higher_is_better: true },
      ],
      machine: hardware.cpu_model,
      notes: [],
    },
    {
      kind: "cpu",
      created_at: "2026-12-21T09:40:00Z",
      label: "after",
      measurements: [
        { name: "cpu.single_thread", value: 1284.5, unit: "ops/s", higher_is_better: true },
        { name: "cpu.multi_thread", value: 9312.0, unit: "ops/s", higher_is_better: true },
      ],
      machine: hardware.cpu_model,
      notes: ["schedutil + EPP=balance_performance"],
    },
  ],

  compare_benchmarks: () => [
    ["cpu.single_thread", 1104.0, 1284.5, 16.3],
    ["cpu.multi_thread", 8010.0, 9312.0, 16.3],
  ],

  reclaimable_space: (): CleanupTarget[] => [
    { id: "apt-cache", label: "APT package cache", bytes: 1_402_000_000, detail: "312 .deb files", safe: true },
    { id: "journal", label: "systemd journal", bytes: 612_000_000, detail: "older than 14 days", safe: true },
    { id: "thumbnails", label: "Thumbnail cache", bytes: 84_000_000, detail: "~/.cache/thumbnails", safe: true },
    { id: "snap", label: "Snap revisions", bytes: 310_000_000, detail: "2 disabled revisions", safe: false },
  ],

  clean_system: () => ["apt cache cleaned (1.4 GB)", "journal vacuumed to 14 days (412 MB)", "thumbnails removed (84 MB)"],

  export_machine: () => "/home/user/tuxforge-machine.yaml",
  import_machine: () => ({
    format: 1,
    created_at: "2026-12-20T18:00:00Z",
    hostname: "old-thinkpad",
    distro_id: "fedora",
    distro_base: "fedora",
    kernel: "6.11.4-301.fc41",
    cpu: "Intel Core i7-8550U",
    ram_gib: 16,
    gpus: ["Intel UHD 620"],
    packages: ["git", "htop", "neovim", "docker-ce"],
    modules: ["kernel", "zram", "devtools"],
    notes: [],
  }),

  list_snapshots: (): Snapshot[] => [
    {
      name: "before-gaming-tuning",
      created_at: "2026-12-20T20:02:11Z",
      backups: ["bk-20261220-200211-aa11bb", "bk-20261220-200211-cc22dd"],
      description: "restore point created by TuxForge",
    },
  ],

  create_snapshot: () => ["/var/lib/tuxforge/snapshots/snapshot-20261221-110000.json"],

  ai_status: (): AiStatus => ({
    enabled: false,
    reachable: false,
    endpoint: "http://127.0.0.1:11434",
    model: "llama3.1:8b",
    patterns: 8,
  }),

  ai_ask: () =>
    "Local models are disabled in this preview. In the app, TuxForge sends this prompt to the Ollama instance on 127.0.0.1 — nothing leaves the machine.\n\n1. Enable the firewall — every listening port is exposed.\n2. Set the battery charge threshold to 80 %.\n3. Move the CPU governor to schedutil with EPP=balance_performance.",

  ai_report: (): JournalMatch[] => [
    {
      title: "Intel Wi-Fi firmware problem",
      advice: "Install linux-firmware and reboot.",
      line: "iwlwifi 0000:03:00.0: Failed to load firmware",
    },
    {
      title: "The OOM killer fired",
      advice: "Enable zram or add swap.",
      line: "Out of memory: Killed process 4242 (firefox)",
    },
  ],

  get_settings: (): Settings => ({
    config: {
      language: "en",
      theme: "dark",
      default_profile: "laptop",
      dry_run_default: true,
      explain: true,
      auto_backup: true,
      backup_retention: 25,
      benchmark_history: 20,
      disabled_modules: [],
      ai: { enabled: false, endpoint: "http://127.0.0.1:11434", model: "llama3.1:8b", timeout_secs: 120 },
    },
    user_path: "~/.config/tuxforge/config.yaml",
    system_path: "/etc/tuxforge/config.yaml",
    defaults: {
      language: null,
      theme: "dark",
      default_profile: "desktop",
      dry_run_default: false,
      explain: false,
      auto_backup: true,
      backup_retention: 25,
      benchmark_history: 20,
      disabled_modules: [],
      ai: { enabled: false, endpoint: "http://127.0.0.1:11434", model: "llama3.1:8b", timeout_secs: 120 },
    },
  }),

  save_settings: (args: { config: Settings["config"] }): Settings => {
    const settings = demo.get_settings();
    return { ...settings, config: args.config };
  },

  reset_settings: () => demo.get_settings(),

  log_tail: () =>
    [
      "2026-12-21T10:14:58Z INFO  tuxforge::engine: scanning 24 modules",
      "2026-12-21T10:14:59Z INFO  tuxforge::engine: driver scan: 19 pci, 6 usb",
      "2026-12-21T10:15:00Z WARN  tuxforge::modules::security::firewall: ufw is inactive",
      "2026-12-21T10:15:01Z INFO  tuxforge::engine: score 66/100 (grade B)",
      "2026-12-21T10:15:02Z INFO  tuxforge::backup: snapshot bk-20261221-101502-a1b2c3 (2 files)",
    ].join("\n"),
};
