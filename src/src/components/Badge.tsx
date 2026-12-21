import { severityClasses, statusClasses, statusLabels } from "../lib/format";

export function SeverityBadge(props: { severity: string }) {
  return (
    <span class={`badge ${severityClasses[props.severity] ?? severityClasses.info}`}>{props.severity}</span>
  );
}

export function StatusBadge(props: { status: string }) {
  return (
    <span class={`badge border-surface-600 bg-surface-700/40 ${statusClasses[props.status] ?? "text-slate-400"}`}>
      {statusLabels[props.status] ?? props.status}
    </span>
  );
}

export function RiskBadge(props: { risk: string }) {
  const tones: Record<string, string> = {
    safe: "text-emerald-300 border-emerald-500/40 bg-emerald-500/10",
    low: "text-accent-300 border-accent-500/40 bg-accent-500/10",
    medium: "text-amber-300 border-amber-500/40 bg-amber-500/10",
    high: "text-rose-300 border-rose-500/40 bg-rose-500/10",
  };
  return <span class={`badge ${tones[props.risk] ?? tones.low}`}>{props.risk}</span>;
}
