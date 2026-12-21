import { Chart, LineController, LineElement, PointElement, LinearScale, CategoryScale, Tooltip, Filler } from "chart.js";
import { createEffect, onCleanup, onMount } from "solid-js";
import type { BenchmarkReport } from "../lib/types";

Chart.register(LineController, LineElement, PointElement, LinearScale, CategoryScale, Tooltip, Filler);

/**
 * Before/after trend for one benchmark measurement. Chart.js is used instead of
 * hand-rolled SVG here because the axis scaling and tooltips are genuinely
 * fiddly; the gauge and the bars stay dependency-free.
 */
export function HistoryChart(props: { reports: BenchmarkReport[]; measurement: string }) {
  let canvas: HTMLCanvasElement | undefined;
  let chart: Chart | undefined;

  const points = () =>
    props.reports
      .map((report) => ({
        at: report.created_at,
        value: report.measurements.find((measurement) => measurement.name === props.measurement)?.value,
      }))
      .filter((point): point is { at: string; value: number } => typeof point.value === "number");

  const draw = () => {
    if (!canvas) return;
    const data = points();
    if (chart) {
      chart.data.labels = data.map((point) => new Date(point.at).toLocaleDateString());
      chart.data.datasets[0].data = data.map((point) => point.value);
      chart.update();
      return;
    }
    chart = new Chart(canvas, {
      type: "line",
      data: {
        labels: data.map((point) => new Date(point.at).toLocaleDateString()),
        datasets: [
          {
            label: props.measurement,
            data: data.map((point) => point.value),
            borderColor: "#06b6d4",
            backgroundColor: "rgba(6, 182, 212, 0.15)",
            fill: true,
            tension: 0.35,
            pointRadius: 3,
            pointBackgroundColor: "#06b6d4",
          },
        ],
      },
      options: {
        responsive: true,
        maintainAspectRatio: false,
        plugins: { legend: { display: false } },
        scales: {
          x: { grid: { color: "rgba(148, 163, 184, 0.08)" }, ticks: { color: "#64748b", font: { size: 10 } } },
          y: { grid: { color: "rgba(148, 163, 184, 0.08)" }, ticks: { color: "#64748b", font: { size: 10 } } },
        },
      },
    });
  };

  onMount(draw);
  createEffect(() => {
    props.reports.length;
    props.measurement;
    draw();
  });
  onCleanup(() => chart?.destroy());

  return <canvas ref={canvas} class="h-40 w-full" />;
}
