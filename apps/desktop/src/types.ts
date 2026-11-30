export type BrowserPanel = "home" | "history" | "bookmarks" | "themes" | "settings";
export type BrowserLayoutMode = "full-view" | "top-url" | "sidebar-url";
export type BrowserTheme = "light" | "dark";

export interface BrowserTab {
  id: string;
  title: string;
  url: string;
  active: boolean;
}

export interface HistoryEntry {
  id: number;
  title: string;
  url: string;
  visitedAt: number;
}

export interface Bookmark {
  id: number;
  title: string;
  url: string;
  createdAt: number;
}
