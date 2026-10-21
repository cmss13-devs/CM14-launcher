import { useCallback, useEffect, useMemo, useRef, useState } from "react";

import type { LauncherConfig, Server } from "../bindings";
import { selectIsAdult, useUiStateStore } from "../stores/uiStateStore";

export function isNsfwServer(server: Server): boolean {
  return server.tags?.includes("nsfw") ?? false;
}

export function useServerFilters(servers: Server[], config: LauncherConfig | null) {
  const filters = useUiStateStore((s) => s.filters);
  const updateFilters = useUiStateStore((s) => s.updateFilters);
  const isAdult = useUiStateStore(selectIsAdult);

  const searchQuery = filters.searchQuery;
  const [filtersOpen, setFiltersOpen] = useState(false);
  const filtersRef = useRef<HTMLDivElement>(null);

  const selectedTags = useMemo(() => new Set(filters.tags), [filters.tags]);
  const showNsfw = isAdult && filters.showNsfw;
  const showOffline = filters.showOffline ?? config?.features.show_offline_servers ?? false;
  const showHubStatus = filters.showHubStatus;
  const selectedRegions = useMemo(() => new Set(filters.regions), [filters.regions]);
  const selectedLanguages = useMemo(() => new Set(filters.languages), [filters.languages]);

  const setShowNsfw = useCallback(
    (value: boolean) => {
      updateFilters({ showNsfw: value });
    },
    [updateFilters],
  );

  const setShowOffline = useCallback(
    (value: boolean) => {
      updateFilters({ showOffline: value });
    },
    [updateFilters],
  );

  const setSearchQuery = useCallback(
    (value: string) => {
      updateFilters({ searchQuery: value });
    },
    [updateFilters],
  );

  const setShowHubStatus = useCallback(
    (value: boolean) => {
      updateFilters({ showHubStatus: value });
    },
    [updateFilters],
  );

  useEffect(() => {
    const handleClickOutside = (event: MouseEvent) => {
      if (filtersRef.current && !filtersRef.current.contains(event.target as Node)) {
        setFiltersOpen(false);
      }
    };
    document.addEventListener("mousedown", handleClickOutside);
    return () => document.removeEventListener("mousedown", handleClickOutside);
  }, []);

  const toggleTag = useCallback(
    (tag: string, on: boolean) => {
      const next = new Set(filters.tags);
      if (on) next.add(tag);
      else next.delete(tag);
      updateFilters({ tags: Array.from(next) });
    },
    [filters.tags, updateFilters],
  );

  const toggleRegion = useCallback(
    (region: string, on: boolean) => {
      const next = new Set(filters.regions);
      if (on) next.add(region);
      else next.delete(region);
      updateFilters({ regions: Array.from(next) });
    },
    [filters.regions, updateFilters],
  );

  const toggleLanguage = useCallback(
    (language: string, on: boolean) => {
      const next = new Set(filters.languages);
      if (on) next.add(language);
      else next.delete(language);
      updateFilters({ languages: Array.from(next) });
    },
    [filters.languages, updateFilters],
  );

  const categories = useMemo(() => {
    const tagSet = new Set<string>();
    for (const server of servers) {
      if (server.tags) for (const tag of server.tags) tagSet.add(tag);
    }
    tagSet.delete("18+");
    tagSet.delete("nsfw");
    const sorted = Array.from(tagSet).sort();

    const pvpIndex = sorted.findIndex((t) => t.toLowerCase() === "pvp");
    if (pvpIndex > 0) {
      const [pvp] = sorted.splice(pvpIndex, 1);
      sorted.unshift(pvp);
    }

    if (config?.features.singleplayer) sorted.push("sandbox");
    return sorted;
  }, [servers, config?.features.singleplayer]);

  const regions = useMemo(() => {
    const regionSet = new Set<string>();
    for (const server of servers) {
      if (server.region) regionSet.add(server.region);
    }
    return Array.from(regionSet).sort();
  }, [servers]);

  const languages = useMemo(() => {
    const langSet = new Set<string>();
    for (const server of servers) {
      if (server.language) langSet.add(server.language);
    }
    return Array.from(langSet).sort();
  }, [servers]);

  useEffect(() => {
    const availableTags = new Set(categories);
    const availableRegions = new Set(regions);
    const availableLangs = new Set(languages);

    const prunedTags = filters.tags.filter((t) => availableTags.has(t));
    const prunedRegions = filters.regions.filter((r) => availableRegions.has(r));
    const prunedLanguages = filters.languages.filter((l) => availableLangs.has(l));

    if (
      prunedTags.length !== filters.tags.length ||
      prunedRegions.length !== filters.regions.length ||
      prunedLanguages.length !== filters.languages.length
    ) {
      updateFilters({
        tags: prunedTags,
        regions: prunedRegions,
        languages: prunedLanguages,
      });
    }
  }, [categories, regions, languages]);

  const hasNsfw = useMemo(() => isAdult && servers.some(isNsfwServer), [servers, isAdult]);
  const hasOffline = useMemo(() => servers.some((s) => s.status !== "available"), [servers]);
  const hasHubStatus = useMemo(
    () => servers.some((s) => (s.hub_status ?? "").length > 0),
    [servers],
  );

  const filteredServers = useMemo(() => {
    const seen = new Set<string>();
    const uniqueServers = servers.filter((server) => {
      if (seen.has(server.url)) return false;
      seen.add(server.url);
      return true;
    });

    let filtered =
      selectedTags.size > 0
        ? uniqueServers.filter((server) => server.tags?.some((t) => selectedTags.has(t)))
        : uniqueServers;

    if (selectedRegions.size > 0) {
      filtered = filtered.filter((server) => server.region && selectedRegions.has(server.region));
    }

    if (selectedLanguages.size > 0) {
      filtered = filtered.filter(
        (server) => server.language && selectedLanguages.has(server.language),
      );
    }

    if (searchQuery.trim()) {
      const query = searchQuery.toLowerCase();
      filtered = filtered.filter((server) => server.name.toLowerCase().includes(query));
    }

    if (!isAdult) {
      filtered = filtered.filter((server) => !server.is_18_plus && !isNsfwServer(server));
    } else if (!showNsfw) {
      filtered = filtered.filter((server) => !isNsfwServer(server));
    }

    if (!showOffline) {
      filtered = filtered.filter((server) => server.status === "available");
    }

    return filtered.sort((a, b) => {
      const aOnline = a.status === "available";
      const bOnline = b.status === "available";
      if (aOnline !== bOnline) return aOnline ? -1 : 1;
      return (b.players ?? 0) - (a.players ?? 0);
    });
  }, [
    servers,
    selectedTags,
    selectedRegions,
    selectedLanguages,
    searchQuery,
    isAdult,
    showNsfw,
    showOffline,
  ]);

  return {
    searchQuery,
    setSearchQuery,
    selectedTags,
    toggleTag,
    showNsfw,
    setShowNsfw,
    hasNsfw,
    showOffline,
    setShowOffline,
    showHubStatus,
    setShowHubStatus,
    selectedRegions,
    toggleRegion,
    regions,
    selectedLanguages,
    toggleLanguage,
    languages,
    filtersOpen,
    setFiltersOpen,
    filtersRef,
    categories,
    hasOffline,
    hasHubStatus,
    filteredServers,
  };
}
