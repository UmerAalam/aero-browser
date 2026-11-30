import { useEffect, useMemo, useRef, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { AnimatePresence, motion } from "motion/react";
import {
  ArrowLeft,
  ArrowRight,
  ArrowUpRight,
  Bookmark,
  BookmarkCheck,
  ChevronDown,
  Clock3,
  Columns2,
  Globe2,
  LayoutPanelTop,
  Moon,
  Palette,
  Plus,
  RotateCw,
  Search,
  Settings2,
  ShieldCheck,
  Sun,
  Waves,
  X,
  type LucideIcon,
} from "lucide-react";
import { useDispatch, useSelector } from "react-redux";
import type { AppDispatch, RootState } from "./store";
import { setBookmarks, setError, setHistory, setPanel, setTabs } from "./store";
import type { Bookmark as BookmarkEntry, BrowserPanel, BrowserTab, HistoryEntry } from "./types";

function messageFrom(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

function IconButton({
  icon: Icon,
  label,
  onClick,
  disabled = false,
  active = false,
}: {
  icon: LucideIcon;
  label: string;
  onClick: () => void;
  disabled?: boolean;
  active?: boolean;
}) {
  return (
    <button
      aria-label={label}
      className={`icon-button${active ? " is-active" : ""}`}
      disabled={disabled}
      onClick={onClick}
      title={label}
      type="button"
    >
      <Icon aria-hidden="true" size={17} strokeWidth={1.8} />
    </button>
  );
}

function App() {
  const dispatch = useDispatch<AppDispatch>();
  const { bookmarks, error, history, panel, tabs } = useSelector(
    (state: RootState) => state,
  );
  const [address, setAddress] = useState("");
  const [splitView, setSplitView] = useState(false);
  const [theme, setTheme] = useState<"light" | "dark">(() => {
    const savedTheme = window.localStorage.getItem("aero-theme");
    return savedTheme === "dark" ? "dark" : "light";
  });
  const [showHorizontalTabs, setShowHorizontalTabs] = useState(
    () => window.localStorage.getItem("aero-show-horizontal-tabs") === "true",
  );
  const addressRef = useRef<HTMLInputElement>(null);
  const activeTab = tabs.find((tab) => tab.active);
  const isBookmarked = useMemo(
    () => Boolean(activeTab?.url && bookmarks.some((bookmark) => bookmark.url === activeTab.url)),
    [activeTab?.url, bookmarks],
  );

  useEffect(() => {
    let disposed = false;
    let unlisten: Array<() => void> = [];

    async function connect() {
      if (!isTauri()) {
        dispatch(
          setError(
            "Aero Browser must run in its native Tauri window to open real web pages.",
          ),
        );
        return;
      }

      try {
        const listeners = await Promise.all([
          listen<BrowserTab[]>("browser://tabs-changed", ({ payload }) => {
            dispatch(setTabs(payload));
          }),
          listen<string>("browser://error", ({ payload }) => {
            dispatch(setError(payload));
          }),
          listen<boolean>("browser://split-changed", ({ payload }) => {
            setSplitView(payload);
          }),
        ]);
        if (disposed) {
          listeners.forEach((stop) => stop());
          return;
        }
        unlisten = listeners;
        dispatch(setTabs(await invoke<BrowserTab[]>("list_tabs")));
        setSplitView(await invoke<boolean>("is_split_view"));
      } catch (connectionError) {
        dispatch(setError(messageFrom(connectionError)));
      }
    }

    void connect();
    return () => {
      disposed = true;
      unlisten.forEach((stop) => stop());
    };
  }, [dispatch]);

  useEffect(() => {
    setAddress(activeTab?.url ?? "");
  }, [activeTab?.id, activeTab?.url]);

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    window.localStorage.setItem("aero-theme", theme);
  }, [theme]);

  useEffect(() => {
    window.localStorage.setItem(
      "aero-show-horizontal-tabs",
      String(showHorizontalTabs),
    );
    if (!isTauri()) return;
    void invoke("set_horizontal_tabs", { enabled: showHorizontalTabs }).catch(
      (error: unknown) => dispatch(setError(messageFrom(error))),
    );
  }, [dispatch, showHorizontalTabs]);

  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "l") {
        event.preventDefault();
        addressRef.current?.focus();
        addressRef.current?.select();
      }
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "t") {
        event.preventDefault();
        void createTab();
      }
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  });

  async function run(action: () => Promise<unknown>) {
    dispatch(setError(null));
    try {
      await action();
    } catch (actionError) {
      dispatch(setError(messageFrom(actionError)));
    }
  }

  async function navigateTo(target: string) {
    await run(async () => {
      await invoke("navigate", { address: target });
      dispatch(setPanel("home"));
    });
  }

  async function showPanel(nextPanel: Exclude<BrowserPanel, "home">) {
    await run(async () => {
      if (panel === nextPanel) {
        await invoke("close_panel");
        dispatch(setPanel("home"));
        return;
      }
      await invoke("open_panel", { panel: nextPanel });
      dispatch(setPanel(nextPanel));
      if (nextPanel === "history") {
        dispatch(setHistory(await invoke<HistoryEntry[]>("list_history")));
      } else if (nextPanel === "bookmarks") {
        dispatch(setBookmarks(await invoke<BookmarkEntry[]>("list_bookmarks")));
      }
    });
  }

  async function createTab() {
    await run(async () => {
      await invoke("create_tab");
      dispatch(setPanel("home"));
    });
  }

  async function toggleSplitView() {
    await run(async () => {
      setSplitView(await invoke<boolean>("toggle_split_view"));
      dispatch(setPanel("home"));
    });
  }

  async function selectTab(id: string) {
    await run(async () => {
      await invoke("activate_tab", { id });
      dispatch(setPanel("home"));
    });
  }

  async function closeTab(id: string) {
    await run(() => invoke("close_tab", { id }));
  }

  async function toggleBookmark() {
    if (!activeTab?.url) return;
    await run(async () => {
      if (isBookmarked) {
        const existing = bookmarks.find((bookmark) => bookmark.url === activeTab.url);
        if (existing) await invoke("remove_bookmark", { id: existing.id });
      } else {
        await invoke("add_bookmark", {
          title: activeTab.title,
          url: activeTab.url,
        });
      }
      dispatch(setBookmarks(await invoke<BookmarkEntry[]>("list_bookmarks")));
    });
  }

  async function openSavedPage(url: string) {
    await navigateTo(url);
  }

  function renderSavedItems() {
    if (panel === "history") {
      return history.map((entry) => (
        <motion.button
          className="saved-item"
          key={`history-${entry.id}`}
          layout
          onClick={() => void openSavedPage(entry.url)}
          type="button"
          whileHover={{ x: 3 }}
          whileTap={{ scale: 0.995 }}
        >
          <span className="saved-icon"><Clock3 size={17} /></span>
          <span className="saved-copy">
            <strong>{entry.title || entry.url}</strong>
            <span>{entry.url}</span>
          </span>
          <span className="saved-date">{new Date(entry.visitedAt * 1000).toLocaleDateString()}</span>
          <ArrowUpRight className="saved-open" size={16} />
        </motion.button>
      ));
    }
    return bookmarks.map((entry) => (
      <motion.button
        className="saved-item"
        key={`bookmark-${entry.id}`}
        layout
        onClick={() => void openSavedPage(entry.url)}
        type="button"
        whileHover={{ x: 3 }}
        whileTap={{ scale: 0.995 }}
      >
        <span className="saved-icon"><Bookmark size={17} /></span>
        <span className="saved-copy">
          <strong>{entry.title || entry.url}</strong>
          <span>{entry.url}</span>
        </span>
        <span className="saved-date">{new Date(entry.createdAt * 1000).toLocaleDateString()}</span>
        <ArrowUpRight className="saved-open" size={16} />
      </motion.button>
    ));
  }

  const savedItems = renderSavedItems();

  return (
    <main
      className="browser-shell relative min-h-screen w-full"
      data-horizontal-tabs={showHorizontalTabs ? "true" : "false"}
      data-theme={theme}
    >
      <aside className="sidebar">
        <a aria-label="Aero Browser home" className="sidebar-brand" href="#" onClick={(event) => event.preventDefault()}>
          <span className="brand-mark"><Waves size={17} strokeWidth={2.2} /></span>
          <span>aero</span>
        </a>
        <button className="workspace-switch" onClick={() => void createTab()} type="button">
          <span className="workspace-avatar">P</span>
          <span className="workspace-copy"><strong>Personal</strong><small>Workspace</small></span>
          <ChevronDown size={14} />
        </button>
        <div className="sidebar-section-label">BROWSER</div>
        <div className="sidebar-tabs-heading">
          <span>Tabs</span>
          <button aria-label="New tab" onClick={() => void createTab()} type="button"><Plus size={15} /></button>
        </div>
        <nav aria-label="Open tabs" className="sidebar-tabs">
          {tabs.map((tab) => (
            <button
              aria-current={tab.active ? "page" : undefined}
              className={`sidebar-tab${tab.active ? " selected" : ""}`}
              key={`side-${tab.id}`}
              onClick={() => void selectTab(tab.id)}
              type="button"
            >
              <Globe2 size={15} />
              <span>{tab.title || "New tab"}</span>
              <span
                aria-label={`Close ${tab.title || "tab"}`}
                className="sidebar-tab-close"
                onClick={(event) => {
                  event.stopPropagation();
                  void closeTab(tab.id);
                }}
                role="button"
                tabIndex={0}
                onKeyDown={(event) => {
                  if (event.key === "Enter" || event.key === " ") {
                    event.stopPropagation();
                    void closeTab(tab.id);
                  }
                }}
              >
                <X size={13} />
              </span>
            </button>
          ))}
        </nav>
        <div className="sidebar-bottom">
          <button className={`sidebar-link${panel === "history" ? " selected" : ""}`} onClick={() => void showPanel("history")} type="button">
            <Clock3 size={16} /><span>History</span>
          </button>
          <button className={`sidebar-link${panel === "bookmarks" ? " selected" : ""}`} onClick={() => void showPanel("bookmarks")} type="button">
            <Bookmark size={16} /><span>Bookmarks</span>
          </button>
          <button className={`sidebar-link${panel === "themes" ? " selected" : ""}`} onClick={() => void showPanel("themes")} type="button">
            <Palette size={16} /><span>Themes</span>
          </button>
          <button className={`sidebar-link${panel === "settings" ? " selected" : ""}`} onClick={() => void showPanel("settings")} type="button">
            <Settings2 size={16} /><span>Settings</span>
          </button>
          <div className="theme-quick-switch">
            <button aria-label="Use light theme" className={theme === "light" ? "selected" : ""} onClick={() => setTheme("light")} type="button"><Sun size={15} /></button>
            <button aria-label="Use dark theme" className={theme === "dark" ? "selected" : ""} onClick={() => setTheme("dark")} type="button"><Moon size={15} /></button>
            <span>Appearance</span>
          </div>
        </div>
      </aside>
      <div className="chrome">
        {showHorizontalTabs && (
          <div className="tab-row">
            <div className="tab-strip">
              {tabs.map((tab) => (
                <motion.div
                  animate={{ opacity: 1, y: 0 }}
                  className={`browser-tab${tab.active ? " selected" : ""}`}
                  initial={{ opacity: 0, y: 4 }}
                  key={tab.id}
                  layout
                  onClick={() => void selectTab(tab.id)}
                  role="tab"
                  aria-selected={tab.active}
                >
                  <Globe2 className="tab-favicon" size={14} />
                  <span className="tab-title">{tab.title || "New tab"}</span>
                  <button
                    aria-label={`Close ${tab.title || "tab"}`}
                    className="tab-close"
                    onClick={(event) => {
                      event.stopPropagation();
                      void closeTab(tab.id);
                    }}
                    type="button"
                  >
                    <X size={13} />
                  </button>
                </motion.div>
              ))}
            </div>
            <IconButton icon={Plus} label="New tab" onClick={() => void createTab()} />
          </div>
        )}

        <div className="toolbar">
          <div className="navigation-actions">
            <IconButton icon={ArrowLeft} label="Go back" onClick={() => void run(() => invoke("go_back"))} />
            <IconButton icon={ArrowRight} label="Go forward" onClick={() => void run(() => invoke("go_forward"))} />
            <IconButton icon={RotateCw} label="Reload page" onClick={() => void run(() => invoke("reload"))} />
          </div>
          <form
            className="address-form"
            onSubmit={(event) => {
              event.preventDefault();
              void navigateTo(address);
            }}
          >
            <ShieldCheck className="address-shield" size={16} />
            <input
              aria-label="Search or enter address"
              autoComplete="off"
              onChange={(event) => setAddress(event.currentTarget.value)}
              placeholder="Search or enter address"
              ref={addressRef}
              spellCheck={false}
              value={address}
            />
            <button aria-label="Go to address" className="address-submit" type="submit">
              <Search size={16} />
            </button>
          </form>
          <div className="toolbar-actions">
            <IconButton
              active={splitView}
              disabled={tabs.length < 2 && !splitView}
              icon={Columns2}
              label={splitView ? "Exit split view" : "Show two tabs side by side"}
              onClick={() => void toggleSplitView()}
            />
            <IconButton
              active={isBookmarked}
              disabled={!activeTab?.url}
              icon={isBookmarked ? BookmarkCheck : Bookmark}
              label={isBookmarked ? "Remove bookmark" : "Bookmark page"}
              onClick={() => void toggleBookmark()}
            />
            <IconButton
              active={panel === "history"}
              icon={Clock3}
              label="History"
              onClick={() => void showPanel("history")}
            />
            <IconButton
              active={panel === "bookmarks"}
              icon={Bookmark}
              label="Bookmarks"
              onClick={() => void showPanel("bookmarks")}
            />
          </div>
        </div>
        <div className="status-row">
          <span><span className="status-dot" />Local browsing</span>
          <span className="shortcut-hint">Ctrl L <i>focus address</i></span>
        </div>
      </div>

      <AnimatePresence mode="wait">
        {panel === "settings" ? (
          <motion.section
            animate={{ opacity: 1, y: 0 }}
            className="library-panel settings-panel"
            exit={{ opacity: 0, y: 8 }}
            initial={{ opacity: 0, y: 8 }}
            key="settings"
          >
            <div className="library-heading">
              <div>
                <span className="eyebrow">MAKE AERO YOURS</span>
                <h1>Settings</h1>
                <p>Choose which browser controls stay visible.</p>
              </div>
            </div>
            <label className="settings-option">
              <span className="settings-option-copy">
                <strong>Show horizontal tabs</strong>
                <span>Keep the top tab bar in addition to the vertical sidebar tabs.</span>
              </span>
              <input
                checked={showHorizontalTabs}
                className="settings-switch"
                onChange={(event) => setShowHorizontalTabs(event.currentTarget.checked)}
                type="checkbox"
              />
            </label>
          </motion.section>
        ) : panel === "themes" ? (
          <motion.section
            animate={{ opacity: 1, y: 0 }}
            className="library-panel themes-panel"
            exit={{ opacity: 0, y: 8 }}
            initial={{ opacity: 0, y: 8 }}
            key="themes"
          >
            <div className="library-heading">
              <div>
                <span className="eyebrow">MAKE IT YOURS</span>
                <h1>Themes</h1>
                <p>Choose the look that feels right for your next tab.</p>
              </div>
            </div>
            <div className="theme-options">
              <button
                aria-pressed={theme === "light"}
                className={`theme-option light-option${theme === "light" ? " selected" : ""}`}
                onClick={() => setTheme("light")}
                type="button"
              >
                <span className="theme-preview light-preview">
                  <span className="preview-sidebar" /><span className="preview-page"><i /><i /><i /></span>
                </span>
                <span className="theme-option-copy"><strong>Light</strong><span>Clear, calm, and easy on the eyes.</span></span>
                <Sun size={17} />
              </button>
              <button
                aria-pressed={theme === "dark"}
                className={`theme-option dark-option${theme === "dark" ? " selected" : ""}`}
                onClick={() => setTheme("dark")}
                type="button"
              >
                <span className="theme-preview dark-preview">
                  <span className="preview-sidebar" /><span className="preview-page"><i /><i /><i /></span>
                </span>
                <span className="theme-option-copy"><strong>Dark</strong><span>Soft contrast for late-night browsing.</span></span>
                <Moon size={17} />
              </button>
            </div>
            <div className="theme-note"><LayoutPanelTop size={15} /><span>More ways to personalize Aero can be added later.</span></div>
          </motion.section>
        ) : panel === "history" || panel === "bookmarks" ? (
          <motion.section
            animate={{ opacity: 1, y: 0 }}
            className="library-panel"
            exit={{ opacity: 0, y: 8 }}
            initial={{ opacity: 0, y: 8 }}
            key={panel}
          >
            <div className="library-heading">
              <div>
                <span className="eyebrow">YOUR LIBRARY</span>
                <h1>{panel === "history" ? "Recently visited" : "Saved for later"}</h1>
                <p>{panel === "history" ? "Your recent browsing stays on this device." : "Your bookmarks are stored privately on this device."}</p>
              </div>
              <button
                aria-label="Close library"
                className="close-library"
                onClick={() =>
                  void run(async () => {
                    await invoke("close_panel");
                    dispatch(setPanel("home"));
                  })
                }
                type="button"
              >
                <X size={18} />
              </button>
            </div>
            <div className="saved-list">
              {savedItems.length ? (
                savedItems
              ) : (
                <div className="empty-library">
                  <span className="empty-mark">{panel === "history" ? <Clock3 size={20} /> : <Bookmark size={20} />}</span>
                  <strong>{panel === "history" ? "Nothing here yet" : "No bookmarks yet"}</strong>
                  <span>{panel === "history" ? "Pages you visit will appear here." : "Save a page with the bookmark button to find it here."}</span>
                </div>
              )}
            </div>
          </motion.section>
        ) : !activeTab?.url ? (
          <motion.section
            animate={{ opacity: 1, y: 0 }}
            className="home-panel"
            exit={{ opacity: 0, y: 12 }}
            initial={{ opacity: 0, y: 12 }}
            key="home"
          >
            <div className="home-content">
              <div className="home-orbit"><Waves size={30} strokeWidth={1.7} /></div>
              <span className="eyebrow">A LITTLE MORE ROOM TO BROWSE</span>
              <h1>Find your next thing.</h1>
              <p>A quiet, local-first browser built around the web you actually use.</p>
              <form
                className="home-search"
                onSubmit={(event) => {
                  event.preventDefault();
                  void navigateTo(address);
                }}
              >
                <Search size={19} />
                <input
                  aria-label="Search the web"
                  onChange={(event) => setAddress(event.currentTarget.value)}
                  placeholder="Search the web or enter a URL"
                  value={address}
                />
                <button type="submit">Explore</button>
              </form>
              <div className="privacy-note">
                <ShieldCheck size={15} />
                <span>History and bookmarks stay on this device.</span>
              </div>
            </div>
          </motion.section>
        ) : null}
      </AnimatePresence>

      <AnimatePresence>
        {error && (
          <motion.div
            animate={{ opacity: 1, y: 0 }}
            className="error-toast"
            exit={{ opacity: 0, y: -4 }}
            initial={{ opacity: 0, y: -4 }}
            role="alert"
          >
            <span>{error}</span>
            <button aria-label="Dismiss error" onClick={() => dispatch(setError(null))} type="button">
              <X size={14} />
            </button>
          </motion.div>
        )}
      </AnimatePresence>
    </main>
  );
}

export default App;
