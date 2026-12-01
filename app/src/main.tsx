import React, { type ReactNode } from "react";
import ReactDOM from "react-dom/client";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { i18n } from "@lingui/core";
import { I18nProvider } from "@lingui/react";
import { App } from "./App";
import { ShortcutsProvider } from "./lib/commands";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { applyTheme } from "./lib/theme";
import { activateLocale, resolveLocale } from "./lib/i18n";

// Fonts ship bundled, not from a CDN — the app works offline.
import "@fontsource-variable/geist";
import "@fontsource-variable/geist-mono";
import "./styles/index.css";

// All app state is a server cache over Tauri commands — no separate store,
// data lives in SQLite. refetchOnWindowFocus is off: the source is local.
const queryClient = new QueryClient({
  defaultOptions: { queries: { refetchOnWindowFocus: false, retry: false } },
});

// Must run before first paint — tokens.css variables are keyed off [data-theme].
applyTheme("system");

// In a plain browser the host is the Rust browser host over HTTP; connected before anything asks.
// Served by a Stonqs server (ADR-1001), a login or a version mismatch may stand in for the app.
const host: Promise<ReactNode> = import.meta.env.VITE_BROWSER_HOST
  ? import("./lib/api/browserHost").then((m) => m.connectBrowserHost()).then(() => null)
  : import.meta.env.VITE_SERVER
    ? import("./components/serverStart").then((m) => m.serverGate())
    : Promise.resolve(null);

// The OS language until the settings arrive; rendering waits for the catalog. `record:tour` opens its profile first.
const ready = import.meta.env.VITE_RECORD_TOUR
  ? import("./lib/ipcTour").then((m) => m.prepareTour())
  : host.then(() => true);

void Promise.all([ready, activateLocale(resolveLocale("system", null)), host]).then(([go, , gate]) => {
  if (!go) return;
  ReactDOM.createRoot(document.getElementById("root")!).render(
    <React.StrictMode>
      <I18nProvider i18n={i18n}>
        <QueryClientProvider client={queryClient}>
          <ErrorBoundary>
            <ShortcutsProvider>{gate ?? <App />}</ShortcutsProvider>
          </ErrorBoundary>
        </QueryClientProvider>
      </I18nProvider>
    </React.StrictMode>,
  );
});
