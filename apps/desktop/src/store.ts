import { configureStore, createSlice, type PayloadAction } from "@reduxjs/toolkit";
import type { Bookmark, BrowserPanel, BrowserTab, HistoryEntry } from "./types";

interface BrowserState {
  tabs: BrowserTab[];
  panel: BrowserPanel;
  history: HistoryEntry[];
  bookmarks: Bookmark[];
  error: string | null;
}

const initialState: BrowserState = {
  tabs: [],
  panel: "home",
  history: [],
  bookmarks: [],
  error: null,
};

const browserSlice = createSlice({
  name: "browser",
  initialState,
  reducers: {
    setTabs(state, action: PayloadAction<BrowserTab[]>) {
      state.tabs = action.payload;
    },
    setPanel(state, action: PayloadAction<BrowserPanel>) {
      state.panel = action.payload;
    },
    setHistory(state, action: PayloadAction<HistoryEntry[]>) {
      state.history = action.payload;
    },
    setBookmarks(state, action: PayloadAction<Bookmark[]>) {
      state.bookmarks = action.payload;
    },
    setError(state, action: PayloadAction<string | null>) {
      state.error = action.payload;
    },
  },
});

export const { setBookmarks, setError, setHistory, setPanel, setTabs } =
  browserSlice.actions;

export const store = configureStore({
  reducer: browserSlice.reducer,
});

export type RootState = ReturnType<typeof store.getState>;
export type AppDispatch = typeof store.dispatch;
