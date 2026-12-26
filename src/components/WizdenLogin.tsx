import { useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";

import { commands, type WizdenAccount } from "../bindings";
import { formatCommandError } from "../lib/formatCommandError";
import { Modal } from "./Modal";

interface Props {
  initialName: string;
  onLogin: (account: WizdenAccount) => void;
  onClose: () => void;
}

export function WizdenLogin({ initialName, onLogin, onClose }: Props) {
  const { t } = useTranslation();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [twoFactor, setTwoFactor] = useState(false);

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (busy) return;
    const form = event.currentTarget;
    const fields = new FormData(form);
    setBusy(true);
    setError("");
    try {
      const result = await commands.wizdenLogin(
        String(fields.get("username")).trim(),
        String(fields.get("password")),
        twoFactor ? String(fields.get("code")).trim() : null,
        fields.has("remember"),
      );
      if (result.status === "ok") {
        form.reset();
        onLogin(result.data);
      } else if (result.error.type === "requires_2fa") {
        setTwoFactor(true);
        setError(t("ss14.codeHelp"));
      } else {
        setError(formatCommandError(result.error));
      }
    } catch {
      setError(t("ss14.failed"));
    } finally {
      setBusy(false);
    }
  }

  return (
    <Modal
      visible
      title={t("ss14.login")}
      onClose={() => {
        if (!busy) onClose();
      }}
      showClose={!busy}
    >
      <form onSubmit={submit} className="modal-body ss14-form">
        <p>{t("ss14.signInHelp")}</p>
        <label>
          {t("ss14.user")}
          <input
            className="search-input"
            name="username"
            autoComplete="username"
            required
            defaultValue={initialName}
            disabled={busy}
            onChange={() => setTwoFactor(false)}
          />
        </label>
        <label>
          {t("ss14.password")}
          <input
            className="search-input"
            name="password"
            type="password"
            autoComplete="current-password"
            required
            disabled={busy}
          />
        </label>
        {twoFactor && (
          <label>
            {t("ss14.code")}
            <input
              className="search-input"
              name="code"
              autoComplete="one-time-code"
              inputMode="numeric"
              required
              disabled={busy}
            />
          </label>
        )}
        <label className="ss14-check">
          <input type="checkbox" name="remember" disabled={busy} />
          {t("ss14.remember")}
        </label>
        {error && (
          <div role="alert" className="server-error">
            {error}
          </div>
        )}
        <button type="submit" className="button" disabled={busy}>
          {t("ss14.login")}
        </button>
        <div className="ss14-bar">
          <button
            type="button"
            className="button-secondary"
            disabled={busy}
            onClick={() =>
              commands.openUrl("https://account.spacestation14.com/Identity/Account/Register")
            }
          >
            {t("common.createAccount")}
          </button>
          <button
            type="button"
            className="button-secondary"
            disabled={busy}
            onClick={() =>
              commands.openUrl("https://account.spacestation14.com/Identity/Account/ForgotPassword")
            }
          >
            {t("ss14.forgot")}
          </button>
        </div>
      </form>
    </Modal>
  );
}
