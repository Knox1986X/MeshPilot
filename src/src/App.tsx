import { HashRouter, Route, useLocation } from "@solidjs/router";
import { Show, createEffect, onMount, type JSX } from "solid-js";
import { animate } from "motion";
import { Sidebar } from "./components/Sidebar";
import { ToastHost } from "./lib/toast";
import { useApp } from "./lib/app";
import { applyTheme } from "./lib/theme";
import Dashboard from "./pages/Dashboard";
import Performance from "./pages/Performance";
import Drivers from "./pages/Drivers";
import Network from "./pages/Network";
import Security from "./pages/Security";
import Desktop from "./pages/Desktop";
import Software from "./pages/Software";
import Hardware from "./pages/Hardware";
import Gaming from "./pages/Gaming";
import Maintenance from "./pages/Maintenance";
import Migration from "./pages/Migration";
import Benchmarks from "./pages/Benchmarks";
import Ai from "./pages/Ai";
import Settings from "./pages/Settings";

function Layout(props: { children?: JSX.Element }) {
  const app = useApp();
  const location = useLocation();

  onMount(() => {
    applyTheme();
    void app.refreshInfo();
    void app.scan();
  });

  // Fade the content in on navigation; Motion One keeps this a one-liner.
  createEffect(() => {
    location.pathname;
    const main = document.getElementById("tf-content");
    if (main) {
      animate(main, { opacity: [0.4, 1], transform: ["translateY(6px)", "translateY(0px)"] }, { duration: 0.18 });
    }
  });

  return (
    <div class="flex h-full">
      <Sidebar />
      <div class="relative flex min-w-0 flex-1 flex-col">
        <Show when={app.isDemo()}>
          <div class="bg-amber-500/10 px-6 py-1 text-center text-[11px] text-amber-200">
            Browser preview — data is simulated. The desktop app talks to the real system.
          </div>
        </Show>
        <main id="tf-content" class="min-h-0 flex-1">
          {props.children}
        </main>
      </div>
      <ToastHost />
    </div>
  );
}

export default function App() {
  return (
    <HashRouter root={Layout}>
      <Route path="/" component={Dashboard} />
      <Route path="/performance" component={Performance} />
      <Route path="/drivers" component={Drivers} />
      <Route path="/network" component={Network} />
      <Route path="/security" component={Security} />
      <Route path="/desktop" component={Desktop} />
      <Route path="/software" component={Software} />
      <Route path="/hardware" component={Hardware} />
      <Route path="/gaming" component={Gaming} />
      <Route path="/maintenance" component={Maintenance} />
      <Route path="/migration" component={Migration} />
      <Route path="/benchmarks" component={Benchmarks} />
      <Route path="/ai" component={Ai} />
      <Route path="/settings" component={Settings} />
    </HashRouter>
  );
}
