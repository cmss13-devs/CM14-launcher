import { useState } from "react";
import { useTranslation } from "react-i18next";

import { commands } from "../bindings";
import { useConnect, useError } from "../hooks";
import { useConfigStore, useSettingsStore } from "../stores";
import { Modal } from "./Modal";

export function Ss14Server() {
  const { t } = useTranslation();
  const { launchSs14 } = useConnect();
  const { showError } = useError();
  const mode = useSettingsStore((s) => s.authMode);
  const [pending, setPending] = useState(false);
  const [linking, setLinking] = useState(false);
  const accountUrl = useConfigStore((s) => s.config?.urls.account_url);
  const supported = mode === "oidc" || mode === "steam";

  async function launch(wizden: boolean, createCm = false) {
    setLinking(false);
    setPending(true);
    try {
      if ((await launchSs14(wizden, createCm)) === "link") setLinking(true);
    } catch (err) {
      showError(err instanceof Error ? err.message : String(err));
    } finally {
      setPending(false);
    }
  }

  return (
    <>
      <Modal visible={linking} title={t("ss14.linkTitle")} onClose={() => setLinking(false)}>
        <div className="modal-body">
          <p>{t("ss14.linkHelp")}</p>
          {accountUrl && (
            <button type="button" className="button" onClick={() => commands.openUrl(accountUrl)}>
              {t("ss14.link")}
            </button>
          )}
          <button type="button" className="button" onClick={() => launch(false)}>
            {t("ss14.check")}
          </button>
          <p>{t("ss14.newWarning")}</p>
          <button type="button" className="button-secondary" onClick={() => launch(false, true)}>
            {t("ss14.new")}
          </button>
        </div>
      </Modal>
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
    </>
  );
}
