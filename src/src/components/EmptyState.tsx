import { Show } from "solid-js";
import { Loader2 } from "lucide-solid";

export function EmptyState(props: { loading?: boolean; message: string }) {
  return (
    <div class="grid place-items-center rounded-xl border border-dashed border-surface-600 py-16 text-sm text-slate-500">
      <Show when={props.loading} fallback={<span>{props.message}</span>}>
        <span class="flex items-center gap-2">
          <Loader2 size={16} class="animate-spin" /> {props.message}
        </span>
      </Show>
    </div>
  );
}
