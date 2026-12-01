import type { ReactNode } from "react";
import { connectServerHost } from "../lib/api/serverHost";
import { ServerLogin, ServerMismatch } from "./ServerGate";

/** What a server-served page shows instead of the app, or `null` once it is signed in. */
export async function serverGate(): Promise<ReactNode> {
  const start = await connectServerHost();
  if (start.kind === "ready") return null;
  return (
    <div className="shell">
      <div className="main">
        <main className="app">
          {start.kind === "login" ? <ServerLogin /> : <ServerMismatch server={start.server} />}
        </main>
      </div>
    </div>
  );
}
