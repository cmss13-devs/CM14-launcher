import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import {
  commands,
  type Ss14Options,
  type Ss14Link,
  type Ss14Route,
  type Ss14Policy,
  type WizdenAccount,
} from "../bindings";
import { useConnect, useError } from "../hooks";
import { formatCommandError } from "../lib/formatCommandError";
import { unwrap } from "../lib/unwrap";
import { useConfigStore, useSettingsStore } from "../stores";
import { Modal } from "./Modal";
import { readList, Ss14Hub } from "./Ss14Hub";
import { WizdenLogin } from "./WizdenLogin";

const accountKey = "ss14.accounts";
const selectionKey = "ss14.selected";
type Progress = "" | "connecting" | "starting" | "updating" | "running";
type LinkState = "check" | "unlinked" | "review" | "requested" | Ss14Link;
type Prompt = { route: Ss14Route; policy: Ss14Policy };

export function Ss14Server({ openBrowser }: { openBrowser?: () => void }) {
  const { t } = useTranslation();
  const { handleSs14Auth } = useConnect();
  const { showError } = useError();
  const mode = useSettingsStore((s) => s.authMode);
  const accountUrl = useConfigStore((s) => s.config?.urls.account_url);
  const supported = mode === "oidc" || mode === "steam";
  const [options, setOptions] = useState<Ss14Options>();
  const [accounts, setAccounts] = useState<WizdenAccount[]>([]);
  const [selected, setSelected] = useState(() => localStorage.getItem(selectionKey));
  const active = accounts.find((account) => account.id === selected) ?? accounts[0];
  const [login, setLogin] = useState<{ name: string; route?: Ss14Route }>();
  const [link, setLink] = useState<LinkState>();
  const [prompt, setPrompt] = useState<Prompt>();
  const [progress, setProgress] = useState<Progress>("");
  const [busy, setBusy] = useState(false);
  const [bundled, setBundled] = useState(false);
  const stockAvailable = !!options?.stock_client;
  const canJoin = bundled || stockAvailable;
  const cmTitle = t(mode === "steam" ? "ss14.useSteam" : "ss14.useCm");

  const compact = Boolean(openBrowser);
  useEffect(() => {
    let current = true;
    const unlisten = listen<Progress | "failed">("ss14-progress", (event) => {
      if (event.payload === "failed") {
        setProgress("");
        showError(t("ss14.failed"));
      } else setProgress(event.payload);
    });
    commands
      .ss14Options()
      .then(unwrap)
      .then((settings) => {
        if (!current) return;
        setOptions(settings);
        setBundled(
          settings.cm_client &&
            (!settings.stock_client || localStorage.getItem("ss14.client") !== "stock"),
        );
      })
      .catch((err) => showError(String(err)));
    if (!compact) {
      commands
        .wizdenAccounts(readList(accountKey))
        .then(unwrap)
        .then((list) => {
          if (current) setAccounts(list);
        })
        .catch((err) => showError(String(err)));
    }
    return () => {
      current = false;
      void unlisten.then((fn) => fn());
    };
  }, [compact]);

  const activeId = active?.id;
  useEffect(() => {
    if (!activeId || compact) return;
    let current = true;
    const timer = window.setInterval(
      async () => {
        try {
          const result = await commands.wizdenRefresh(activeId);
          if (!current) return;
          if (result.status === "ok") {
            setAccounts((list) => list.map((item) => (item.id === activeId ? result.data : item)));
          } else if (result.error.type === "token_expired") {
            window.clearInterval(timer);
            showError(formatCommandError(result.error));
          }
        } catch {
          // A temporary outage should not discard the saved login. Joining rechecks it.
        }
      },
      30 * 60 * 1000,
    );
    return () => {
      current = false;
      window.clearInterval(timer);
    };
  }, [activeId, compact]);

  function choose(id: string) {
    setSelected(id);
    localStorage.setItem(selectionKey, id);
  }

  function persist(list: WizdenAccount[]) {
    setAccounts(list);
    // Only opaque account IDs and UI preferences are persisted by the webview.
    localStorage.setItem(
      accountKey,
      JSON.stringify(list.filter((a) => a.remembered).map((a) => a.id)),
    );
  }

  function update(account: WizdenAccount) {
    persist([...accounts.filter((a) => a.id !== account.id), account]);
    choose(account.id);
  }

  async function logout() {
    if (!active) return;
    setBusy(true);
    try {
      const revoked = unwrap(await commands.wizdenLogout(active.id));
      const remaining = accounts.filter((a) => a.id !== active.id);
      persist(remaining);
      choose(remaining[0]?.id ?? "");
      if (!revoked) showError(t("ss14.revocation"));
    } catch (err) {
      showError(String(err));
    } finally {
      setBusy(false);
    }
  }

  async function launch(route: Ss14Route, accepted: Ss14Policy | null = null) {
    if (busy) return;
    setLink(undefined);
    setPrompt(undefined);
    setBusy(true);
    setProgress("connecting");
    try {
      const result = await commands.launchSs14(route, accepted);
      setProgress("");
      if (result.status === "error") {
        const error = result.error;
        if (error.type === "ss14_link_required") setLink("unlinked");
        else if (error.type === "ss14_migration_required") setLink("requested");
        else if (
          (error.type === "not_authenticated" || error.type === "token_expired") &&
          "id" in route &&
          route.id
        ) {
          setLogin({ name: active?.name ?? "", route });
          showError(formatCommandError(error));
        } else if (error.type !== "cancelled") showError(formatCommandError(error));
        return;
      }
      const { account, auth_error, policy } = result.data;
      if (auth_error) {
        handleSs14Auth(auth_error);
        return;
      }
      if (policy) {
        const url = new URL(policy.link);
        if (!["http:", "https:"].includes(url.protocol) || url.username || url.password)
          throw new Error(t("ss14.policy"));
        setPrompt({ route, policy });
        return;
      }
      if (account) update(account);
      if (route.kind !== "external") setProgress("running");
    } catch (err) {
      setProgress("");
      showError(String(err));
    } finally {
      setBusy(false);
    }
  }

  function joinWizden(address?: string) {
    const id = active?.id ?? "";
    const route: Ss14Route = address
      ? { kind: "server", address, id }
      : { kind: "cm14", id, create: false, bundled };
    if (active) void launch(route);
    else setLogin({ name: "", route });
  }

  function joinCm(create = false) {
    void launch({ kind: "cm14", id: null, create, bundled });
  }

  async function checkLink() {
    setBusy(true);
    try {
      const result = await commands.ss14LinkStatus();
      if (result.status === "ok") setLink(result.data);
      else if (result.error.type === "ss14_migration_required") setLink("review");
      else if (result.error.type === "ss14_link_required") setLink("unlinked");
      else showError(formatCommandError(result.error));
    } catch (err) {
      showError(String(err));
    } finally {
      setBusy(false);
    }
  }

  const cmRow = options?.cm_address && (
    <div className="server-item ss14-pin">
      <div className="server-item-row">
        <div className="server-info">
          <div className="server-name">{t("ss14.name")}</div>
          <div className="server-details">
            {openBrowser ? (
              t(supported ? (mode === "steam" ? "ss14.steam" : "ss14.cm") : "ss14.unsupported")
            ) : options.cm_client ? (
              <select
                value={bundled ? "cm" : "stock"}
                disabled={busy}
                aria-label={t("ss14.client")}
                className="search-input"
                onChange={(event) => {
                  setBundled(event.target.value === "cm");
                  localStorage.setItem("ss14.client", event.target.value);
                }}
              >
                <option value="cm">{t("ss14.bundled")}</option>
                {stockAvailable && <option value="stock">{t("ss14.stock")}</option>}
              </select>
            ) : (
              t("ss14.stock")
            )}
          </div>
        </div>
        {openBrowser ? (
          <button type="button" className="button-secondary" disabled={busy} onClick={openBrowser}>
            {t("ss14.servers")}
          </button>
        ) : (
          <button
            type="button"
            className="button-secondary"
            disabled={busy || !canJoin}
            onClick={() => joinWizden()}
          >
            {t("ss14.useWizden")}
          </button>
        )}
        <button
          type="button"
          className="button-secondary"
          disabled={busy}
          onClick={() => launch({ kind: "external" })}
        >
          {t("ss14.wizden")}
        </button>
        {supported && (
          <button
            type="button"
            className="button-secondary"
            disabled={busy}
            onClick={() => setLink("check")}
          >
            {t("ss14.checkAccount")}
          </button>
        )}
        <button
          type="button"
          className="button connect-button"
          disabled={busy || !supported || !canJoin}
          onClick={() => joinCm()}
        >
          {cmTitle}
        </button>
      </div>
    </div>
  );

  return (
    <>
      {!openBrowser && (
        <div className="ss14-bar">
          {active ? (
            <>
              <label>
                {t("ss14.identity")}
                <select
                  value={active.id}
                  disabled={busy}
                  onChange={(e) => choose(e.target.value)}
                  className="search-input"
                >
                  {accounts.map((a) => (
                    <option key={a.id} value={a.id}>
                      {a.name}
                    </option>
                  ))}
                </select>
              </label>
              <button
                type="button"
                className="button-secondary"
                disabled={busy}
                onClick={() => logout()}
              >
                {t("common.logout")}
              </button>
            </>
          ) : (
            <span className="server-details">{t("ss14.guest")}</span>
          )}
          <button
            type="button"
            className={active ? "button-secondary" : "button"}
            disabled={busy}
            onClick={() => setLogin({ name: "" })}
          >
            {t(active ? "ss14.add" : "ss14.login")}
          </button>
        </div>
      )}
      {cmRow}
      {!openBrowser && options && !stockAvailable && (
        <div className="server-error">{t("ss14.noUpdater")}</div>
      )}
      {progress && (
        <div className="ss14-stats" role="status">
          <span>{t(`ss14.${progress}`)}</span>
          {progress === "updating" && (
            <button
              className="button-secondary"
              type="button"
              onClick={() => commands.cancelSs14()}
            >
              {t("common.cancel")}
            </button>
          )}
        </div>
      )}
      {!openBrowser && <Ss14Hub disabled={busy || !stockAvailable} onJoin={joinWizden} />}
      {login && (
        <WizdenLogin
          initialName={login.name}
          onClose={() => setLogin(undefined)}
          onLogin={(account) => {
            update(account);
            setLogin(undefined);
            if (login.route && login.route.kind !== "external")
              void launch({ ...login.route, id: account.id });
          }}
        />
      )}
      {prompt && (
        <Modal visible title={t("ss14.policy")} onClose={() => setPrompt(undefined)}>
          <div className="modal-body ss14-form">
            <p>
              {t("ss14.review", {
                server: prompt.route.kind === "server" ? prompt.route.address : options?.cm_address,
              })}
            </p>
            <code>{prompt.policy.link}</code>
            <button
              type="button"
              className="button-secondary"
              onClick={() => commands.openUrl(prompt.policy.link)}
            >
              {t("ss14.readPolicy")}
            </button>
            <button
              type="button"
              className="button"
              onClick={() => launch(prompt.route, prompt.policy)}
            >
              {t("common.accept")}
            </button>
            <button type="button" className="button-secondary" onClick={() => setPrompt(undefined)}>
              {t("common.decline")}
            </button>
          </div>
        </Modal>
      )}
      {link && (
        <Modal visible title={t("ss14.linkTitle")} onClose={() => setLink(undefined)}>
          <div className="modal-body ss14-form">
            {typeof link === "object" ? (
              <>
                <strong>{link.userName}</strong>
                <code>{link.userId}</code>
                <p>{t(link.registered ? "ss14.registered" : "ss14.ready")}</p>
                {active && <p>{t(active.id === link.userId ? "ss14.matched" : "ss14.mismatch")}</p>}
              </>
            ) : link === "review" || link === "requested" ? (
              <p>{t(link === "review" ? "ss14.migration" : "ss14.requested")}</p>
            ) : (
              <p>{t("ss14.linkHelp")}</p>
            )}
            {accountUrl && (
              <button
                type="button"
                className="button-secondary"
                onClick={() => commands.openUrl(accountUrl)}
              >
                {t("ss14.link")}
              </button>
            )}
            <button
              type="button"
              className="button-secondary"
              disabled={busy}
              onClick={() => checkLink()}
            >
              {t("ss14.checkOnly")}
            </button>
            {canJoin && (
              <button type="button" className="button" disabled={busy} onClick={() => joinCm()}>
                {link === "unlinked" ? t("ss14.check") : cmTitle}
              </button>
            )}
            {link === "unlinked" && canJoin && (
              <>
                <p>{t("ss14.newWarning")}</p>
                <button
                  type="button"
                  className="button-secondary"
                  disabled={busy}
                  onClick={() => joinCm(true)}
                >
                  {t("ss14.new")}
                </button>
              </>
            )}
          </div>
        </Modal>
      )}
    </>
  );
}
