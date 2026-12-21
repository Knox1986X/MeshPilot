/** Small formatting helpers shared by every page. */

export function humanBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = bytes;
  let unit = 0;
  while (value >= 1000 && unit < units.length - 1) {
    value /= 1000;
    unit += 1;
  }
  return `${value >= 100 || unit === 0 ? Math.round(value) : value.toFixed(1)} ${units[unit]}`;
}

export function humanDuration(seconds: number): string {
  if (seconds < 60) return `${Math.round(seconds)} s`;
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${minutes} min`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours} h ${minutes % 60} min`;
  return `${Math.floor(hours / 24)} d ${hours % 24} h`;
}

export function humanDate(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return iso;
  return date.toLocaleString(undefined, {
    year: "numeric",
    month: "short",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  });
}

export function percent(value: number, total: number): number {
  if (total <= 0) return 0;
  return Math.round((value / total) * 100);
}

/** Colour band for a 0–100 score; used by the gauge, bars and badges. */
export function scoreTone(score: number): "excellent" | "good" | "fair" | "poor" {
  if (score >= 85) return "excellent";
  if (score >= 65) return "good";
  if (score >= 45) return "fair";
  return "poor";
}

export const scoreClasses: Record<ReturnType<typeof scoreTone>, string> = {
  excellent: "text-emerald-400 border-emerald-500/40 bg-emerald-500/10",
  good: "text-accent-300 border-accent-500/40 bg-accent-500/10",
  fair: "text-amber-300 border-amber-500/40 bg-amber-500/10",
  poor: "text-rose-400 border-rose-500/40 bg-rose-500/10",
};

export const severityClasses: Record<string, string> = {
  info: "text-slate-400 border-slate-600 bg-slate-700/30",
  warning: "text-amber-300 border-amber-500/40 bg-amber-500/10",
  critical: "text-rose-400 border-rose-500/40 bg-rose-500/10",
};

export const statusClasses: Record<string, string> = {
  optimal: "text-emerald-400",
  can_improve: "text-amber-300",
  problem: "text-rose-400",
  unsupported: "text-slate-500",
};

export const statusLabels: Record<string, string> = {
  optimal: "Optimal",
  can_improve: "Can improve",
  problem: "Problem",
  unsupported: "Unsupported",
};

export function riskLabel(risk: string): string {
  return risk.charAt(0).toUpperCase() + risk.slice(1);
}
