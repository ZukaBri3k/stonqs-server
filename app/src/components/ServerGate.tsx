import { useState } from "react";
import { useMutation } from "@tanstack/react-query";
import { useLingui } from "@lingui/react/macro";
import { signIn, type SignIn } from "../lib/api/serverHost";
import { Field, Form, Gate, SecretInput } from "./ui";

/** The web app's door to its server (ADR-1002): the access password, asked once per browser. */
export function ServerLogin() {
  const { t } = useLingui();
  const [password, setPassword] = useState("");
  const login = useMutation({
    mutationFn: async () => {
      const outcome: SignIn = await signIn(password);
      if (outcome === "ok") return window.location.reload();
      // Already worded here, so the form shows it as it is.
      throw new Error(
        outcome === "wrong"
          ? t`That password is not right.`
          : outcome === "throttled"
            ? t`Too many attempts. Wait a minute, then try again.`
            : t`The server did not answer. Try again shortly.`,
      );
    },
  });

  return (
    <Gate title={t`Sign in to your server`} lead={t`Enter the password this Stonqs server was set up with.`}>
      <Form
        onSubmit={() => login.mutate()}
        busy={login.isPending}
        error={login.error}
        ready={password.length > 0}
        submitLabel={t`Sign in`}
        busyLabel={t`Signing in…`}
      >
        <Field label={t`Password`}>
          <SecretInput autoComplete="current-password" autoFocus value={password} onChange={setPassword} />
        </Field>
      </Form>
    </Gate>
  );
}

/** The page and its server are different builds; nothing would answer reliably (ADR-1001). */
export function ServerMismatch({ server }: { server: string }) {
  const { t } = useLingui();
  const app = import.meta.env.VITE_APP_VERSION as string;
  return (
    <Gate
      title={t`Versions do not match`}
      lead={t`This page is version ${app} and the server is version ${server}. Reload the page; if this stays, update the server.`}
    >
      {null}
    </Gate>
  );
}
