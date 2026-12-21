/** Dark by default, light as the alternative, following the config when asked. */

import { createSignal } from "solid-js";

export type Theme = "dark" | "light" | "system";

const [theme, setThemeSignal] = createSignal<Theme>(readStored());

function readStored(): Theme {
  try {
    const stored = localStorage.getItem("tuxforge.theme");
    if (stored === "dark" || stored === "light" || stored === "system") return stored;
  } catch {
    /* ignore */
  }
  return "dark";
}

export function resolvedTheme(): "dark" | "light" {
  const current = theme();
  if (current !== "system") return current;
  const prefersDark =
    typeof window !== "undefined" && window.matchMedia("(prefers-color-scheme: dark)").matches;
  return prefersDark ? "dark" : "light";
}

export function applyTheme(): void {
  const root = document.documentElement;
  const resolved = resolvedTheme();
  root.classList.toggle("light", resolved === "light");
  root.classList.toggle("dark", resolved === "dark");
  root.style.setProperty("--tf-bg", resolved === "dark" ? "#0b0f14" : "#f6f8fa");
  root.style.setProperty("--tf-panel", resolved === "dark" ? "#111721" : "#ffffff");
  root.style.setProperty("--tf-border", resolved === "dark" ? "#1f2a3a" : "#d8dee9");
}

export function useTheme() {
  return {
    theme,
    setTheme: (next: Theme) => {
      setThemeSignal(next);
      try {
        localStorage.setItem("tuxforge.theme", next);
      } catch {
        /* ignore */
      }
      applyTheme();
    },
  };
}

export { theme };
