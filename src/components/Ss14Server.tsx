import { useState } from "react";
import { useTranslation } from "react-i18next";

import { useConnect, useError } from "../hooks";
import { useSettingsStore } from "../stores";

export function Ss14Server() {
  const { t } = useTranslation();
  const { launchSs14 } = useConnect();
  const { showError } = useError();
  const mode = useSettingsStore((s) => s.authMode);
  const [pending, setPending] = useState(false);
  const supported = mode === "oidc" || mode === "steam";

  async function launch(wizden: boolean) {
    setPending(true);
    try {
      await launchSs14(wizden);
    } catch (err) {
      showError(err instanceof Error ? err.message : String(err));
    } finally {
      setPending(false);
    }
  }

  return (
    <div className="server-item">
      <div className="server-item-row">
        <div className="server-info">
          <div className="server-name">{t("ss14.name")}</div>
          <div className="server-details">
            {supported ? t(mode === "steam" ? "ss14.steam" : "ss14.cm") : t("ss14.unsupported")}
          </div>
        </div>
        <button
          type="button"
          className="button-secondary"
          disabled={pending}
          onClick={() => launch(true)}
        >
          {t("ss14.wizden")}
        </button>
        <button
          type="button"
          className="button connect-button"
          disabled={pending || !supported}
          onClick={() => launch(false)}
        >
          {t(pending ? "ss14.joining" : "ss14.join")}
        </button>
      </div>
    </div>
  );
}
