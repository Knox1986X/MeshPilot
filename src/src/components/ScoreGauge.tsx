import { Show } from "solid-js";
import { useI18n } from "../lib/i18n";
import { resolvedTheme } from "../lib/theme";

/**
 * 0–100 arc gauge. Pure SVG so it renders identically in the webview and the
 * browser preview without a charting dependency.
 */
export function ScoreGauge(props: { score: number; grade?: string; size?: number }) {
  const { t } = useI18n();
  const size = () => props.size ?? 176;
  const radius = () => size() / 2 - 12;
  const circumference = () => 2 * Math.PI * radius();
  const dash = () => (Math.max(0, Math.min(100, props.score)) / 100) * circumference();
  const color = () =>
    props.score >= 85 ? "#34d399" : props.score >= 65 ? "#06b6d4" : props.score >= 45 ? "#fbbf24" : "#fb7185";

  return (
    <div class="relative grid place-items-center" style={{ width: `${size()}px`, height: `${size()}px` }}>
      <svg width={size()} height={size()} class="-rotate-90">
        <circle
          cx={size() / 2}
          cy={size() / 2}
          r={radius()}
          fill="none"
          stroke={resolvedTheme() === "dark" ? "#1f2a3a" : "#e2e8f0"}
          stroke-width="10"
        />
        <circle
          cx={size() / 2}
          cy={size() / 2}
          r={radius()}
          fill="none"
          stroke={color()}
          stroke-width="10"
          stroke-linecap="round"
          stroke-dasharray={`${dash()} ${circumference()}`}
          style={{ transition: "stroke-dasharray 600ms ease, stroke 300ms ease" }}
        />
      </svg>
      <div class="absolute text-center">
        <p class="font-mono text-4xl font-bold text-white">{props.score}</p>
        <p class="text-[11px] uppercase tracking-widest text-slate-500">{t("common.score")}</p>
        <Show when={props.grade}>
          <p class="mt-1 text-sm font-semibold" style={{ color: color() }}>
            {props.grade}
          </p>
        </Show>
      </div>
    </div>
  );
}
