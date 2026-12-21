/** Tiny toast queue; `push` is callable from anywhere. */

import { For } from "solid-js";
import { createStore } from "solid-js/store";

type Kind = "success" | "error" | "info";

interface Toast {
  id: number;
  kind: Kind;
  message: string;
}

const [toasts, setToasts] = createStore<{ items: Toast[] }>({ items: [] });
let nextId = 1;

export function pushToast(kind: Kind, message: string): void {
  const id = nextId++;
  setToasts("items", (items) => [...items, { id, kind, message }]);
  setTimeout(() => {
    setToasts("items", (items) => items.filter((toast) => toast.id !== id));
  }, 6000);
}

const tones: Record<Kind, string> = {
  success: "border-emerald-500/40 bg-emerald-500/10 text-emerald-200",
  error: "border-rose-500/40 bg-rose-500/10 text-rose-200",
  info: "border-accent-500/40 bg-accent-500/10 text-accent-100",
};

export function ToastHost() {
  return (
    <div class="pointer-events-none fixed bottom-5 right-5 z-50 flex w-80 flex-col gap-2">
      <For each={toasts.items}>
        {(toast) => (
          <div
            class={`animate-fade-in rounded-lg border px-4 py-3 text-sm shadow-lg backdrop-blur ${tones[toast.kind]}`}
            role="status"
          >
            {toast.message}
          </div>
        )}
      </For>
    </div>
  );
}
