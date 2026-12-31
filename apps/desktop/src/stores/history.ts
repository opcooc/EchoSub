import { create } from "zustand";
import { api, errorText } from "@/lib/ipc";
import type { ExportFormat, HistoryPage, HistoryQuery, HistoryRange, SubtitleRecord } from "@/lib/types";

const PAGE_SIZE = 20;

export interface HistoryFilters {
  search: string;
  range: HistoryRange;
  fromMs: number | null;
  toMs: number | null;
  finalsOnly: boolean;
}

interface HistoryState {
  items: SubtitleRecord[];
  total: number;
  loading: boolean;
  loadingMore: boolean;
  error: string | null;
  filters: HistoryFilters;
  offset: number;
  load: (override?: Partial<HistoryFilters>) => Promise<void>;
  loadMore: () => Promise<void>;
  setFilters: (patch: Partial<HistoryFilters>) => Promise<void>;
  remove: (id: number) => Promise<void>;
  clear: () => Promise<void>;
  exportRecords: (format: ExportFormat, path?: string) => Promise<string>;
}

function toQuery(filters: HistoryFilters, offset: number, limit: number): HistoryQuery {
  const query: HistoryQuery = { range: filters.range, finalsOnly: filters.finalsOnly, limit, offset };
  const search = filters.search.trim();
  if (search) query.search = search;
  if (filters.range === "custom") {
    if (filters.fromMs !== null) query.fromMs = filters.fromMs;
    if (filters.toMs !== null) query.toMs = filters.toMs;
  }
  return query;
}

export const useHistoryStore = create<HistoryState>((set, get) => ({
  items: [],
  total: 0,
  loading: false,
  loadingMore: false,
  error: null,
  filters: { search: "", range: "all", fromMs: null, toMs: null, finalsOnly: false },
  offset: 0,

  load: async (override) => {
    const filters = { ...get().filters, ...(override ?? {}) };
    set({ filters, loading: true, error: null });
    try {
      const page: HistoryPage = await api.getHistory(toQuery(filters, 0, PAGE_SIZE));
      set({ items: page.items, total: page.total, offset: page.items.length, loading: false });
    } catch (error) {
      set({ loading: false, error: errorText(error) });
    }
  },

  loadMore: async () => {
    const { filters, items, total, loadingMore, offset } = get();
    if (loadingMore || items.length >= total) return;
    set({ loadingMore: true });
    try {
      const page = await api.getHistory(toQuery(filters, offset, PAGE_SIZE));
      const existing = new Set(items.map((r) => r.id));
      const merged = [...items, ...page.items.filter((r) => !existing.has(r.id))];
      set({ items: merged, total: page.total, offset: offset + page.items.length, loadingMore: false });
    } catch (error) {
      set({ loadingMore: false, error: errorText(error) });
    }
  },

  setFilters: async (patch) => {
    await get().load(patch);
  },

  remove: async (id) => {
    try {
      await api.deleteHistoryRecord(id);
      set((s) => ({
        items: s.items.filter((r) => r.id !== id),
        total: Math.max(0, s.total - 1),
      }));
    } catch (error) {
      set({ error: errorText(error) });
      throw error;
    }
  },

  clear: async () => {
    try {
      await api.clearHistory();
      set({ items: [], total: 0, offset: 0 });
    } catch (error) {
      set({ error: errorText(error) });
      throw error;
    }
  },

  exportRecords: async (format, path) => {
    return api.exportSubtitles(format, path);
  },
}));
