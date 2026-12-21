/* @refresh reload */
import { render } from "solid-js/web";
import App from "./App";
import { AppProvider } from "./lib/app";
import { I18nProvider } from "./lib/i18n";
import "./styles/global.css";

const root = document.getElementById("root");
if (!root) throw new Error("#root is missing from index.html");

render(
  () => (
    <I18nProvider>
      <AppProvider>
        <App />
      </AppProvider>
    </I18nProvider>
  ),
  root,
);
