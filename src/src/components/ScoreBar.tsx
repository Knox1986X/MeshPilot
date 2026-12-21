import { scoreTone } from "../lib/format";

const tones: Record<string, string> = {
  excellent: "bg-emerald-400",
  good: "bg-accent-400",
  fair: "bg-amber-400",
  poor: "bg-rose-400",
};

export function ScoreBar(props: { score: number; label?: string; hint?: string; compact?: boolean }) {
  return (
    <div class="space-y-1">
      <div class="flex items-center justify-between text-xs">
        <span class="text-slate-400">{props.label}</span>
        <span class="font-mono text-slate-300">{props.score}</span>
      </div>
      <div
        class="overflow-hidden rounded-full bg-surface-700"
        classList={{ "h-1.5": props.compact, "h-2": !props.compact }}
      >
        <div
          class={`h-full rounded-full transition-all duration-500 ${tones[scoreTone(props.score)]}`}
          style={{ width: `${Math.max(2, Math.min(100, props.score))}%` }}
        />
      </div>
      {props.hint && <p class="text-[11px] text-slate-600">{props.hint}</p>}
    </div>
  );
}
