/**
 * The app served by a self-hosted server (ADR-1001), built with `VITE_SERVER`: every IPC call goes
 * to `POST /api/<command>` on the page's own origin, carried by an `HttpOnly` cookie the page never
 * reads (ADR-1002). Loaded only behind that flag, before anything asks.
 */
import { emit } from "@tauri-apps/api/event";
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";

/** What the page shows before the app: the app itself, a login, or a version to fix first. */
export type ServerStart = { kind: "ready" } | { kind: "login" } | { kind: "mismatch"; server: string };

const APP_VERSION: string = import.meta.env.VITE_APP_VERSION;

/** The protocol is the command catalogue itself, so both sides must be the same build (ADR-1001). */
export function startFrom(server: string | null, signedIn: boolean): ServerStart {
  if (server !== null && server !== APP_VERSION) return { kind: "mismatch", server };
  return signedIn ? { kind: "ready" } : { kind: "login" };
}

/** Tauri's own plugins, which have no command on a server. */
function plugin(command: string): unknown {
  switch (command) {
    case "plugin:app|version":
      return APP_VERSION;
    case "plugin:notification|is_permission_granted":
      return false;
    default:
      return null;
  }
}

// eslint-disable-next-line lingui/no-unlocalized-strings -- a media type, not text
const JSON_BODY = { "content-type": "application/json" };

/** `/api/<path>` on the page's own origin, where the cookie goes and nowhere else. */
async function apiCall(path: string, init?: RequestInit): Promise<{ status: number; body: unknown }> {
  // eslint-disable-next-line lingui/no-unlocalized-strings -- a path on the server, not text
  const response = await fetch(`/api/${path}`, { credentials: "same-origin", ...init });
  const body: unknown = await response.json().catch(() => null);
  return { status: response.status, body };
}

export async function connectServerHost(): Promise<ServerStart> {
  const version = await apiCall("version");
  const server = (version.body as { version?: string } | null)?.version ?? null;
  const session = await apiCall("session");
  const start = startFrom(server, session.status === 200);
  if (start.kind !== "ready") return start;

  mockWindows("main");
  mockIPC(
    async (command, payload) => {
      // eslint-disable-next-line lingui/no-unlocalized-strings -- Tauri's plugin prefix, not text
      if (command.startsWith("plugin:")) return plugin(command);
      const { status, body } = await apiCall(command, {
        method: "POST",
        headers: JSON_BODY,
        body: JSON.stringify(payload ?? {}),
      });
      // Logged out meanwhile (password changed, device revoked): the page starts over at the login.
      if (status === 401) window.location.reload();
      if (status !== 200 || body === null) {
        throw { code: "internal", message: `the server answered ${status} to ${command}` };
      }
      const answer = body as { ok: unknown } | { err: unknown };
      if ("err" in answer) throw answer.err;
      // The "system" language of a page is the browser's, not the server's.
      if (command === "app_status") return { ...(answer.ok as object), system_locale: navigator.language };
      return answer.ok;
    },
    { shouldMockEvents: true },
  );
  hearServer();
  return start;
}

/** The events a window listens to (`events.ts`), as the server pushes them for this device's profile. */
const PUSHED = ["data:changed", "market:progress"];

/** Another device's write reaches this page the way the desktop host's own event would (ADR-1003). */
function hearServer(): void {
  // eslint-disable-next-line lingui/no-unlocalized-strings -- a path on the server, not text
  const source = new EventSource("/api/events");
  for (const name of PUSHED) {
    source.addEventListener(
      name,
      (message) => void emit(name, JSON.parse((message as MessageEvent<string>).data)),
    );
  }
}

/** How a sign-in went; the gate words each one. */
export type SignIn = "ok" | "wrong" | "throttled" | "failed";

/** Signs this browser in; the server answers with the cookie, never with the token. */
export async function signIn(password: string): Promise<SignIn> {
  const { status } = await apiCall("login", {
    method: "POST",
    headers: JSON_BODY,
    body: JSON.stringify({ password, device: deviceName() }),
  });
  if (status === 200) return "ok";
  if (status === 401) return "wrong";
  if (status === 429) return "throttled";
  return "failed";
}

/** What the device list will show for this browser; never sent anywhere else. */
function deviceName(): string {
  const agent = navigator.userAgent;
  const browser = /Firefox|Edg|Chrome|Safari/.exec(agent)?.[0] ?? "";
  const system = /iPhone|iPad|Android|Mac OS X|Windows|Linux/.exec(agent)?.[0] ?? "";
  return [browser, system].filter(Boolean).join(" · ");
}
