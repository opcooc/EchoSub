import { create } from "zustand";
import type { Subtitle } from "@/lib/types";

export interface SubtitleEntry extends Subtitle {
  /** Translation text of the previous revision (used for incremental highlight). */
  prevText?: string;
  /** Source text of the previous revision. */
  prevSource?: string;
  revision: number;
  updatedAt: number;
  firstAt: number;
}

interface SubtitlesState {
  items: SubtitleEntry[];
  keepCount: number;
  autoScroll: boolean;
  unread: number;
  push: (subtitle: Subtitle, keepCount?: number) => void;
  setKeepCount: (n: number) => void;
  setAutoScroll: (value: boolean) => void;
  markRead: () => void;
  clear: () => void;
}

export const useSubtitlesStore = create<SubtitlesState>((set, get) => ({
  items: [],
  keepCount: 200,
  autoScroll: true,
  unread: 0,

  push: (subtitle, keepCount) => {
    const state = get();
    const cap = Math.max(20, Math.min(500, keepCount ?? state.keepCount));
    const index = state.items.findIndex(
      (item) => item.utteranceId === subtitle.utteranceId && item.speaker === subtitle.speaker,
    );
    const now = Date.now();
    let items: SubtitleEntry[];
    let isNewEntry = false;

    if (index >= 0) {
      const existing = state.items[index];
      const updated: SubtitleEntry = {
        ...existing,
        ...subtitle,
        prevText: existing.text,
        prevSource: existing.source,
        revision: existing.revision + 1,
        updatedAt: now,
      };
      items = state.items.slice();
      items[index] = updated;
    } else {
      isNewEntry = true;
      const entry: SubtitleEntry = {
        ...subtitle,
        prevText: undefined,
        prevSource: undefined,
        revision: 1,
        updatedAt: now,
        firstAt: now,
      };
      items = [...state.items, entry];
    }

    if (items.length > cap) {
      items = items.slice(items.length - cap);
    }

    set({
      items,
      keepCount: cap,
      unread: !state.autoScroll && isNewEntry ? state.unread + 1 : state.unread,
    });
  },

  setKeepCount: (n) => {
    const cap = Math.max(20, Math.min(500, Math.round(n)));
    const items = get().items;
    set({ keepCount: cap, items: items.length > cap ? items.slice(items.length - cap) : items });
  },

  setAutoScroll: (value) => {
    if (value) set({ autoScroll: true, unread: 0 });
    else set({ autoScroll: false });
  },

  markRead: () => set({ unread: 0 }),

  clear: () => set({ items: [], unread: 0 }),
}));
