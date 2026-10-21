import { create } from "zustand";
import { createTauriStore } from "@tauri-store/zustand";

interface UiFilters {
  tags: string[];
  showNsfw: boolean;
  showOffline: boolean | null;
  showHubStatus: boolean;
  regions: string[];
  languages: string[];
  searchQuery: string;
}

interface RecentConnection {
  serverId: string | null;
  address: string;
  serverName: string | null;
}

const MAX_RECENT_CONNECTIONS = 20;

type AgeStatus = "adult" | "minor";

type UiState = {
  [key: string]: unknown;
  recentConnections: RecentConnection[];
  lastViewMode: string | null;
  lastReadAnnouncement: string | null;
  ageStatus: AgeStatus | null;
  filters: UiFilters;
};

interface UiStateActions {
  addRecentConnection: (connection: RecentConnection) => void;
  setLastViewMode: (mode: string) => void;
  setLastReadAnnouncement: (id: string) => void;
  setAgeStatus: (status: AgeStatus) => void;
  updateFilters: (patch: Partial<UiFilters>) => void;
}

export type { AgeStatus, UiFilters, RecentConnection };

export const useUiStateStore = create<UiState & UiStateActions>()((set, get) => ({
  recentConnections: [],
  lastViewMode: null,
  lastReadAnnouncement: null,
  ageStatus: null,
  filters: {
    tags: [],
    showNsfw: false,
    showOffline: null,
    showHubStatus: false,
    regions: [],
    languages: [],
    searchQuery: "",
  },

  addRecentConnection: (connection) => {
    const existing = get().recentConnections;
    const deduped = existing.filter(
      (c) => c.address.toLowerCase() !== connection.address.toLowerCase(),
    );
    set({
      recentConnections: [connection, ...deduped].slice(0, MAX_RECENT_CONNECTIONS),
    });
  },
  setLastViewMode: (mode) => set({ lastViewMode: mode }),
  setLastReadAnnouncement: (id) => set({ lastReadAnnouncement: id }),
  setAgeStatus: (status) => set({ ageStatus: status }),
  updateFilters: (patch) => set({ filters: { ...get().filters, ...patch } }),
}));

export function getAge(dob: Date, now = new Date()): number {
  let age = now.getFullYear() - dob.getFullYear();
  const monthDiff = now.getMonth() - dob.getMonth();
  if (monthDiff < 0 || (monthDiff === 0 && now.getDate() < dob.getDate())) {
    age--;
  }
  return age;
}

export function selectIsAdult(state: UiState): boolean {
  return state.ageStatus === "adult";
}

export function selectNeedsAgeCheck(state: UiState): boolean {
  return !state.ageStatus;
}

export const useUiStateHydrated = create<boolean>()(() => false);

export const uiStateTauriStore = createTauriStore("ui-state", useUiStateStore, {
  autoStart: false,
  saveOnChange: true,
  saveStrategy: "debounce",
  saveInterval: 500,
});

uiStateTauriStore.start().finally(() => useUiStateHydrated.setState(true, true));
