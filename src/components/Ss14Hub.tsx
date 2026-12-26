import { useEffect, useMemo, useState, type FormEvent } from "react";
import { useTranslation } from "react-i18next";

import { commands, type Ss14ServerEntry } from "../bindings";
import { formatCommandError } from "../lib/formatCommandError";
import { selectIsAdult, useUiStateStore } from "../stores/uiStateStore";
import { Modal } from "./Modal";

interface Props {
  disabled: boolean;
  onJoin: (address: string) => void;
}

export function readList(key: string): string[] {
  try {
    const list: unknown = JSON.parse(localStorage.getItem(key) ?? "[]");
    if (Array.isArray(list)) return list.filter((v): v is string => typeof v === "string");
  } catch {
    /* Ignore an invalid local preference. */
  }
  return [];
}

const favoritesKey = "ss14.favorites";

export function Ss14Hub({ disabled, onJoin }: Props) {
  const { t } = useTranslation();
  const [servers, setServers] = useState<Ss14ServerEntry[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [refresh, setRefresh] = useState(0);
  const [query, setQuery] = useState("");
  const [favorites, setFavorites] = useState(() => readList(favoritesKey));
  const [stars, setStars] = useState(false);
  const [playing, setPlaying] = useState(false);
  const [space, setSpace] = useState(false);
  const [direct, setDirect] = useState(false);
  const isAdult = useUiStateStore(selectIsAdult);
  const showAdult = useUiStateStore((s) => s.filters.showNsfw);
  const updateFilters = useUiStateStore((s) => s.updateFilters);

  useEffect(() => {
    let alive = true;
    let timer: number;
    async function update() {
      setLoading(true);
      try {
        const result = await commands.ss14Servers();
        if (!alive) return;
        if (result.status === "ok") {
          setServers(result.data);
          setError("");
        } else setError(formatCommandError(result.error));
      } catch (err) {
        if (alive) setError(String(err));
      } finally {
        if (alive) {
          setLoading(false);
          timer = window.setTimeout(update, 30000);
        }
      }
    }
    void update();
    return () => {
      alive = false;
      window.clearTimeout(timer);
    };
  }, [refresh]);

  const visible = useMemo(() => {
    const words = query.toLowerCase().trim().split(/\s+/);
    return servers
      .filter((s) => {
        if (
          (!showAdult || !isAdult) &&
          s.tags.some((tag) => ["nsfw", "18+", "erp"].includes(tag.toLowerCase()))
        )
          return false;
        if (stars && !favorites.includes(s.address)) return false;
        if (playing && !s.players) return false;
        if (space && s.capacity && s.players >= s.capacity) return false;
        const text = [s.name, s.address, ...s.tags].join(" ").toLowerCase();
        return words.every((word) => text.includes(word));
      })
      .sort(
        (a, b) =>
          Number(favorites.includes(b.address)) - Number(favorites.includes(a.address)) ||
          b.players - a.players ||
          a.name.localeCompare(b.name),
      );
  }, [query, servers, stars, favorites, space, playing, showAdult, isAdult]);

  function favorite(address: string) {
    const next = favorites.includes(address)
      ? favorites.filter((a) => a !== address)
      : [...favorites, address];
    setFavorites(next);
    localStorage.setItem(favoritesKey, JSON.stringify(next));
  }

  function connect(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const address = String(new FormData(event.currentTarget).get("address")).trim();
    if (!address) return;
    setDirect(false);
    onJoin(address);
  }

  return (
    <>
      <div className="ss14-bar">
        <input
          type="search"
          className="search-input"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          aria-label={t("ss14.search")}
          placeholder={t("ss14.search")}
        />
        <label>
          <input type="checkbox" checked={stars} onChange={(e) => setStars(e.target.checked)} />
          {t("ss14.stars")}
        </label>
        <label>
          <input type="checkbox" checked={playing} onChange={(e) => setPlaying(e.target.checked)} />
          {t("ss14.playing")}
        </label>
        <label>
          <input type="checkbox" checked={space} onChange={(e) => setSpace(e.target.checked)} />
          {t("ss14.space")}
        </label>
        {isAdult && (
          <label>
            <input
              type="checkbox"
              checked={showAdult}
              onChange={(e) => updateFilters({ showNsfw: e.target.checked })}
            />
            {t("ss14.adult")}
          </label>
        )}
        <button
          type="button"
          className="button-secondary"
          disabled={loading}
          onClick={() => setRefresh((v) => v + 1)}
        >
          {t("common.refresh")}
        </button>
        <button
          type="button"
          className="button-secondary"
          disabled={disabled}
          onClick={() => setDirect(true)}
        >
          {t("ss14.direct")}
        </button>
      </div>
      <div className="ss14-stats">
        <span>
          {t("ss14.online", {
            count: visible.length,
            players: visible.reduce((sum, s) => sum + s.players, 0),
          })}
        </span>
        <span>{t("ss14.public")}</span>
      </div>
      {error && (
        <div className="server-error" role="alert">
          {error}
        </div>
      )}
      <div className="server-list ss14-list">
        {!visible.length && !error && (
          <div className="server-loading">{t(loading ? "servers.loading" : "ss14.empty")}</div>
        )}
        {visible.map((s) => (
          <div key={s.address} className="server-item">
            <div className="server-item-row">
              <button
                className="ss14-star"
                type="button"
                aria-label={t("ss14.favorite")}
                aria-pressed={favorites.includes(s.address)}
                onClick={() => favorite(s.address)}
              >
                {favorites.includes(s.address) ? "★" : "☆"}
              </button>
              <div className="server-info">
                <div className="server-name" dir="auto" title={s.name}>
                  {s.name}
                </div>
                <div className="server-details" title={s.address}>
                  {[s.address, ...s.tags.slice(0, 5)].join(" · ")}
                </div>
              </div>
              <span className="server-counts">
                {s.players}
                {s.capacity ? ` / ${s.capacity}` : ""}
              </span>
              <button
                type="button"
                className="button connect-button"
                disabled={disabled}
                onClick={() => onJoin(s.address)}
              >
                {t("common.join")}
              </button>
            </div>
          </div>
        ))}
      </div>
      <Modal visible={direct} title={t("ss14.direct")} onClose={() => setDirect(false)}>
        <form onSubmit={connect} className="modal-body ss14-form">
          <label>
            {t("ss14.address")}
            <input
              name="address"
              className="search-input"
              required
              maxLength={2048}
              placeholder="ss14://host:1212"
            />
          </label>
          <button type="submit" className="button">
            {t("common.join")}
          </button>
        </form>
      </Modal>
    </>
  );
}
