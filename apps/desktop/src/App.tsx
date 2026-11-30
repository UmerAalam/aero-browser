import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  ArrowLeft,
  ArrowRight,
  Bookmark,
  Check,
  Columns2,
  Compass,
  Globe2,
  History,
  Home,
  LayoutPanelTop,
  Maximize2,
  Moon,
  PanelLeftClose,
  PanelLeftOpen,
  Palette,
  Plus,
  RotateCw,
  Search,
  Settings,
  ShieldCheck,
  Sparkles,
  Sun,
  X,
} from "lucide-react";
import { AnimatePresence, motion } from "motion/react";
import { useEffect, useMemo, useRef, useState, type FormEvent, type ReactNode, type SyntheticEvent } from "react";
import { useDispatch, useSelector } from "react-redux";
import type { AppDispatch, RootState } from "./store";
import { setBookmarks, setError, setHistory, setPanel, setTabs } from "./store";
import type { Bookmark as SavedBookmark, BrowserLayoutMode, BrowserTab, BrowserTheme, HistoryEntry } from "./types";

const layoutOptions: Array<{ mode: BrowserLayoutMode; label: string; description: string }> = [
  { mode: "full-view", label: "Full view", description: "Let the page fill the entire window." },
  { mode: "top-url", label: "Top address bar", description: "Keep tabs in the sidebar and the address above the page." },
  { mode: "sidebar-url", label: "Sidebar address bar", description: "Keep navigation controls above tabs in the sidebar." },
];

function storedHorizontalTabs(): boolean {
  try {
    return window.localStorage.getItem("aero.showHorizontalTabs") === "true";
  } catch {
    return false;
  }
}

function storedTheme(): BrowserTheme {
  try {
    return window.localStorage.getItem("aero.theme") === "dark" ? "dark" : "light";
  } catch {
    return "light";
  }
}

function errorText(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

function faviconUrl(address: string): string | undefined {
  try {
    const url = new URL(address);
    if (url.protocol !== "http:" && url.protocol !== "https:") return undefined;
    return new URL("/favicon.ico", url.origin).href;
  } catch {
    return undefined;
  }
}

function IconButton({
  label,
  children,
  onClick,
  active = false,
  disabled = false,
  className = "",
}: {
  label: string;
  children: ReactNode;
  onClick: () => void;
  active?: boolean;
  disabled?: boolean;
  className?: string;
}) {
  return (
    <button
      type="button"
      className={`icon-button${active ? " active" : ""}${className ? ` ${className}` : ""}`}
      aria-label={label}
      title={label}
      disabled={disabled}
      onClick={onClick}
    >
      {children}
    </button>
  );
}

function Favicon({ url }: { url: string }) {
  const source = faviconUrl(url);
  return (
    <span className="tab-favicon" aria-hidden="true">
      <Globe2 size={16} strokeWidth={1.8} />
      {source && <img src={source} alt="" onError={(event) => { event.currentTarget.style.display = "none"; }} />}
    </span>
  );
}

export default function App() {
  const dispatch = useDispatch<AppDispatch>();
  const tabs = useSelector((state: RootState) => state.tabs);
  const panel = useSelector((state: RootState) => state.panel);
  const history = useSelector((state: RootState) => state.history);
  const bookmarks = useSelector((state: RootState) => state.bookmarks);
  const error = useSelector((state: RootState) => state.error);
  const [layoutMode, setLayoutMode] = useState<BrowserLayoutMode>("top-url");
  const [sidebarCollapsed, setSidebarCollapsed] = useState(false);
  const [showHorizontalTabs, setShowHorizontalTabs] = useState(storedHorizontalTabs);
  const [theme, setTheme] = useState<BrowserTheme>(storedTheme);
  const [address, setAddress] = useState("");
  const [homeQuery, setHomeQuery] = useState("");
  const [splitView, setSplitView] = useState(false);
  const [bookmarkPending, setBookmarkPending] = useState(false);
  const addressRef = useRef<HTMLInputElement>(null);
  const currentTab = useMemo(() => tabs.find((tab) => tab.active), [tabs]);
  const activeUrl = currentTab?.url ?? "";
  const isBookmarked = bookmarks.some((bookmark) => bookmark.url === activeUrl);

  const reportFailure = (failure: unknown) => dispatch(setError(errorText(failure)));
  const perform = async <T,>(action: () => Promise<T>): Promise<T | null> => {
    try {
      return await action();
    } catch (failure) {
      reportFailure(failure);
      return null;
    }
  };

  useEffect(() => {
    if (!isTauri()) return;
    let disposed = false;
    const unlisteners: Array<() => void> = [];
    void (async () => {
      try {
        unlisteners.push(
          await listen<BrowserTab[]>("browser://tabs-changed", ({ payload }) => dispatch(setTabs(payload))),
          await listen<boolean>("browser://split-changed", ({ payload }) => setSplitView(payload)),
          await listen<string>("browser://layout-mode-changed", ({ payload }) => {
            if (payload === "full-view" || payload === "top-url" || payload === "sidebar-url") {
              setLayoutMode(payload);
            } else {
              reportFailure(`Received an unsupported browser layout: ${payload}`);
            }
          }),
          await listen<string>("browser://error", ({ payload }) => dispatch(setError(payload))),
        );
        if (disposed) unlisteners.forEach((unlisten) => unlisten());
        const existingTabs = await invoke<BrowserTab[]>("list_tabs");
        if (!disposed) dispatch(setTabs(existingTabs));
      } catch (failure) {
        if (!disposed) reportFailure(failure);
      }
    })();
    return () => {
      disposed = true;
      unlisteners.forEach((unlisten) => unlisten());
    };
  }, [dispatch]);

  useEffect(() => {
    setAddress(activeUrl);
  }, [activeUrl]);

  useEffect(() => {
    if (!isTauri()) return;
    void perform(() => invoke("set_browser_layout", { mode: layoutMode, sidebarCollapsed }));
  }, [layoutMode, sidebarCollapsed]);

  useEffect(() => {
    if (!isTauri()) return;
    try {
      window.localStorage.setItem("aero.showHorizontalTabs", String(showHorizontalTabs));
    } catch (failure) {
      reportFailure(`Could not save the horizontal tab preference: ${errorText(failure)}`);
    }
    void perform(() => invoke("set_horizontal_tabs", { enabled: showHorizontalTabs }));
  }, [showHorizontalTabs]);

  useEffect(() => {
    try {
      window.localStorage.setItem("aero.theme", theme);
    } catch (failure) {
      reportFailure(`Could not save the appearance preference: ${errorText(failure)}`);
    }
  }, [theme]);

  useEffect(() => {
    if (!isTauri() || (panel !== "history" && panel !== "bookmarks")) return;
    void perform(async () => {
      if (panel === "history") dispatch(setHistory(await invoke<HistoryEntry[]>("list_history")));
      else dispatch(setBookmarks(await invoke<SavedBookmark[]>("list_bookmarks")));
    });
  }, [dispatch, panel]);

  useEffect(() => {
    if (!isTauri()) return;
    const handleKeyDown = (event: KeyboardEvent) => {
      const key = event.key.toLowerCase();
      if ((event.ctrlKey || event.metaKey) && key === "l") {
        event.preventDefault();
        if (layoutMode === "full-view") setLayoutMode("top-url");
        window.setTimeout(() => addressRef.current?.focus(), 60);
      } else if ((event.ctrlKey || event.metaKey) && key === "t") {
        event.preventDefault();
        void perform(() => invoke("create_tab"));
      } else if (event.key === "Escape" && layoutMode === "full-view") {
        setLayoutMode("top-url");
      } else if ((event.ctrlKey || event.metaKey) && event.shiftKey && key === "f") {
        event.preventDefault();
        setLayoutMode((mode) => mode === "full-view" ? "top-url" : "full-view");
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [layoutMode]);

  const createTab = () => {
    if (isTauri()) void perform(() => invoke("create_tab"));
  };

  const activateTab = (id: string) => {
    if (isTauri()) void perform(() => invoke("activate_tab", { id }));
  };

  const closeTab = (event: Pick<SyntheticEvent, "stopPropagation">, id: string) => {
    event.stopPropagation();
    if (isTauri()) void perform(() => invoke("close_tab", { id }));
  };

  const submitAddress = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    const target = address.trim();
    if (target && isTauri()) {
      void perform(() => invoke("navigate", { address: target }));
      dispatch(setPanel("home"));
    }
  };

  const submitHomeSearch = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    const target = homeQuery.trim();
    if (target && isTauri()) {
      void perform(() => invoke("navigate", { address: target }));
      dispatch(setPanel("home"));
    }
  };

  const toggleBookmark = async () => {
    if (!activeUrl || !isTauri() || bookmarkPending) return;
    setBookmarkPending(true);
    const result = await perform(async () => {
      if (isBookmarked) {
        const bookmark = bookmarks.find((item) => item.url === activeUrl);
        if (bookmark) await invoke("remove_bookmark", { id: bookmark.id });
      } else {
        await invoke("add_bookmark", { title: currentTab?.title ?? activeUrl, url: activeUrl });
      }
      dispatch(setBookmarks(await invoke<SavedBookmark[]>("list_bookmarks")));
    });
    setBookmarkPending(false);
    if (result !== null) dispatch(setError(null));
  };

  const toggleSplit = () => {
    if (isTauri()) void perform(() => invoke<boolean>("toggle_split_view")).then((enabled) => {
      if (enabled !== null) setSplitView(enabled);
    });
  };

  const navigateTo = (url: string) => {
    if (isTauri()) {
      setAddress(url);
      void perform(() => invoke("navigate", { address: url }));
      dispatch(setPanel("home"));
    }
  };

  const openPanel = (nextPanel: "home" | "history" | "bookmarks" | "themes" | "settings") => {
    dispatch(setPanel(nextPanel));
    if (isTauri()) void perform(() => invoke("open_panel", { panel: nextPanel }));
  };

  const addressBar = (className = "") => (
    <form className={`address-form${className ? ` ${className}` : ""}`} onSubmit={submitAddress}>
      <ShieldCheck className="address-shield" size={15} strokeWidth={1.8} aria-hidden="true" />
      <input
        ref={addressRef}
        aria-label="Address or search"
        value={address}
        onChange={(event) => setAddress(event.target.value)}
        onFocus={(event) => event.currentTarget.select()}
        placeholder="Search or enter address"
        spellCheck={false}
      />
      {address && (
        <IconButton label="Clear address" onClick={() => setAddress("")} className="address-clear">
          <X size={14} />
        </IconButton>
      )}
    </form>
  );

  const tabItem = (tab: BrowserTab, horizontal = false) => (
    <motion.button
      key={tab.id}
      type="button"
      className={`browser-tab${horizontal ? " horizontal-tab" : " vertical-tab"}${tab.active ? " selected" : ""}`}
      title={tab.url || tab.title || "New tab"}
      aria-label={`${tab.title || "New tab"}${tab.url ? `, ${tab.url}` : ""}`}
      aria-current={tab.active ? "page" : undefined}
      onClick={() => activateTab(tab.id)}
      whileHover={{ scale: 1.015 }}
      whileTap={{ scale: 0.975 }}
      layout
    >
      <Favicon url={tab.url} />
      <span className="tab-url">{tab.url || tab.title || "New tab"}</span>
      <span
        className="tab-close"
        role="button"
        aria-label={`Close ${tab.title || "tab"}`}
        tabIndex={0}
        onClick={(event) => closeTab(event, tab.id)}
        onKeyDown={(event) => {
          if (event.key === "Enter" || event.key === " ") {
            event.preventDefault();
            closeTab(event, tab.id);
          }
        }}
      >
        <X size={13} />
      </span>
    </motion.button>
  );

  const savedItems = (items: Array<HistoryEntry | SavedBookmark>, emptyTitle: string, emptyBody: string) => (
    items.length ? (
      <div className="saved-list">
        {items.map((item) => (
          <motion.button
            type="button"
            className="saved-item"
            key={item.id}
            onClick={() => navigateTo(item.url)}
            whileHover={{ x: 3 }}
            initial={{ opacity: 0, y: 5 }}
            animate={{ opacity: 1, y: 0 }}
          >
            <Favicon url={item.url} />
            <span className="saved-copy">
              <span className="saved-title">{item.title || item.url}</span>
              <span className="saved-url">{item.url}</span>
            </span>
            <ArrowRight size={15} />
          </motion.button>
        ))}
      </div>
    ) : (
      <div className="empty-state">
        <span className="empty-icon"><Compass size={23} strokeWidth={1.6} /></span>
        <h3>{emptyTitle}</h3>
        <p>{emptyBody}</p>
      </div>
    )
  );

  const renderThemes = () => (
    <section className="settings-page theme-page">
      <div className="page-heading">
        <span className="page-eyebrow">MAKE IT YOURS</span>
        <h1>Themes</h1>
        <p>Choose the surface that feels right for your browser.</p>
      </div>
      <div className="theme-options">
        <button
          type="button"
          className={`theme-option theme-light${theme === "light" ? " selected" : ""}`}
          aria-pressed={theme === "light"}
          onClick={() => setTheme("light")}
        >
          <span className="theme-swatch light-swatch">
            <i /><i /><i />
          </span>
          <span className="theme-option-copy">
            <strong><Sun size={15} /> Light</strong>
            <small>Bright surfaces with crisp monochrome contrast.</small>
          </span>
          <span className="theme-check">{theme === "light" && <Check size={14} />}</span>
        </button>
        <button
          type="button"
          className={`theme-option theme-dark${theme === "dark" ? " selected" : ""}`}
          aria-pressed={theme === "dark"}
          onClick={() => setTheme("dark")}
        >
          <span className="theme-swatch dark-swatch">
            <i /><i /><i />
          </span>
          <span className="theme-option-copy">
            <strong><Moon size={15} /> Dark</strong>
            <small>Deep charcoal surfaces with soft, readable contrast.</small>
          </span>
          <span className="theme-check">{theme === "dark" && <Check size={14} />}</span>
        </button>
      </div>
      <p className="theme-note">Your choice is saved on this device.</p>
    </section>
  );

  const renderSettings = () => (
    <section className="settings-page">
      <div className="page-heading">
        <span className="page-eyebrow">PERSONALIZE</span>
        <h1>Settings</h1>
        <p>Make Aero feel like your own.</p>
      </div>
      <div className="settings-section">
        <div className="settings-section-heading">
          <div className="settings-section-icon"><LayoutPanelTop size={17} /></div>
          <div><h2>Layout</h2><p>Choose how browser controls fit your flow.</p></div>
        </div>
        <div className="layout-options">
          {layoutOptions.map((option) => (
            <button
              type="button"
              key={option.mode}
              className={`layout-option${layoutMode === option.mode ? " selected" : ""}`}
              aria-pressed={layoutMode === option.mode}
              onClick={() => {
                setLayoutMode(option.mode);
                if (option.mode === "full-view") dispatch(setPanel("home"));
              }}
            >
              <span className={`layout-preview preview-${option.mode}`}>
                <i className="preview-sidebar" />
                <i className="preview-toolbar" />
                <i className="preview-content" />
              </span>
              <span className="layout-option-copy">
                <strong>{option.label}</strong>
                <small>{option.description}</small>
              </span>
              <span className="layout-check">{layoutMode === option.mode && <Check size={14} />}</span>
            </button>
          ))}
        </div>
      </div>
      <div className="settings-section preference-section">
        <div className="settings-section-heading">
          <div className="settings-section-icon"><Columns2 size={17} /></div>
          <div><h2>Tabs</h2><p>Keep your vertical tabs, with an optional second tab strip.</p></div>
        </div>
        <button
          type="button"
          className="preference-row"
          role="switch"
          aria-checked={showHorizontalTabs}
          onClick={() => setShowHorizontalTabs((enabled) => !enabled)}
        >
          <span className="preference-copy">
            <strong>Show horizontal tab bar</strong>
            <small>Display a second tab strip above the browser view.</small>
          </span>
          <span className={`switch-track${showHorizontalTabs ? " enabled" : ""}`}><span /></span>
        </button>
      </div>
      <div className="settings-section appearance-section">
        <div className="settings-section-heading">
          <div className="settings-section-icon"><Sparkles size={17} /></div>
          <div><h2>Appearance</h2><p>Choose a light or dark browser surface.</p></div>
        </div>
        <button type="button" className="theme-launcher" onClick={() => openPanel("themes")}>
          <span><Palette size={16} /> Theme preferences</span><ArrowRight size={16} />
        </button>
      </div>
    </section>
  );

  const renderMainPanel = () => {
    if (panel === "settings") return renderSettings();
    if (panel === "themes") return renderThemes();
    if (panel === "history") {
      return (
        <section className="library-page">
          <div className="page-heading">
            <span className="page-eyebrow">YOUR JOURNEY</span>
            <h1>History</h1>
            <p>Pick up where you left off.</p>
          </div>
          {savedItems(history, "A fresh start", "Pages you visit will find their way here.")}
        </section>
      );
    }
    if (panel === "bookmarks") {
      return (
        <section className="library-page">
          <div className="page-heading">
            <span className="page-eyebrow">SAVED FOR LATER</span>
            <h1>Bookmarks</h1>
            <p>Your favorite places, close at hand.</p>
          </div>
          {savedItems(bookmarks, "Nothing saved just yet", "Bookmark a page and it will be waiting here.")}
        </section>
      );
    }
    if (currentTab?.url) return null;
    return (
      <section className={`home-page${layoutMode === "full-view" ? " full-home" : ""}`}>
        <div className="home-content">
          <motion.div
            className="home-mark"
            initial={{ scale: 0.9, opacity: 0 }}
            animate={{ scale: 1, opacity: 1 }}
            transition={{ type: "spring", stiffness: 260, damping: 22 }}
          >
            <Compass size={28} strokeWidth={1.5} />
          </motion.div>
          <span className="page-eyebrow">A LITTLE ROOM TO EXPLORE</span>
          <h1>Go where your<br /><span>curiosity takes you.</span></h1>
          <p>One calm place for all the places you want to go.</p>
          <form className="home-search" onSubmit={submitHomeSearch}>
            <Search size={17} strokeWidth={1.8} aria-hidden="true" />
            <input
              aria-label="Search the web"
              placeholder="Search the web or enter an address"
              value={homeQuery}
              onChange={(event) => setHomeQuery(event.target.value)}
              spellCheck={false}
            />
            <button type="submit" aria-label="Search"><ArrowRight size={17} /></button>
          </form>
          <div className="home-hint"><span className="key-cap">Ctrl</span><span className="key-cap">L</span><span>to jump to the address bar</span></div>
        </div>
      </section>
    );
  };

  return (
    <main
      className="browser-shell"
      data-layout-mode={layoutMode}
      data-sidebar-collapsed={sidebarCollapsed}
      data-horizontal-tabs={showHorizontalTabs}
      data-theme={theme}
      data-panel={panel}
    >
      <aside className="sidebar">
        <div className="sidebar-brand">
          <a className="brand" href="#" onClick={(event) => { event.preventDefault(); openPanel("home"); }} aria-label="Aero home">
            <span className="brand-mark"><Compass size={18} strokeWidth={1.8} /></span>
            <span className="brand-name">aero</span>
          </a>
          {layoutMode === "sidebar-url" && (
            <IconButton
              label={sidebarCollapsed ? "Expand sidebar" : "Collapse sidebar"}
              onClick={() => setSidebarCollapsed((collapsed) => !collapsed)}
              className="collapse-sidebar"
            >
              {sidebarCollapsed ? <PanelLeftOpen size={17} /> : <PanelLeftClose size={17} />}
            </IconButton>
          )}
        </div>

        {layoutMode === "sidebar-url" && (
          <div className={`sidebar-navigation${sidebarCollapsed ? " compact" : ""}`}>
            <div className="sidebar-nav-buttons">
              <IconButton label="Back" onClick={() => isTauri() && void perform(() => invoke("go_back"))}><ArrowLeft size={16} /></IconButton>
              <IconButton label="Forward" onClick={() => isTauri() && void perform(() => invoke("go_forward"))}><ArrowRight size={16} /></IconButton>
              <IconButton label="Reload" onClick={() => isTauri() && void perform(() => invoke("reload"))}><RotateCw size={15} /></IconButton>
            </div>
            {!sidebarCollapsed ? addressBar("sidebar-address") : (
              <IconButton label="Show address bar" onClick={() => setSidebarCollapsed(false)} className="compact-search"><Search size={16} /></IconButton>
            )}
          </div>
        )}

        <div className="sidebar-tabs-heading">
          {!sidebarCollapsed && <span>Tabs</span>}
          <IconButton label="New tab" onClick={createTab} className="new-tab-button"><Plus size={16} /></IconButton>
        </div>
        <nav className="vertical-tabs" aria-label="Browser tabs">
          <AnimatePresence initial={false}>
            {tabs.map((tab) => tabItem(tab))}
          </AnimatePresence>
          {!tabs.length && !sidebarCollapsed && <span className="no-tabs">Your tabs will appear here</span>}
        </nav>

        {layoutMode === "sidebar-url" && !sidebarCollapsed && (
          <div className="sidebar-page-actions">
            <IconButton label="Toggle split view" active={splitView} onClick={toggleSplit}><Columns2 size={16} /></IconButton>
            <IconButton label={isBookmarked ? "Remove bookmark" : "Bookmark page"} active={isBookmarked} disabled={!activeUrl} onClick={() => void toggleBookmark()}>
              <Bookmark size={16} fill={isBookmarked ? "currentColor" : "none"} />
            </IconButton>
          </div>
        )}

        <div className="sidebar-footer">
          <IconButton label="Home" active={panel === "home"} onClick={() => openPanel("home")}><Home size={17} /></IconButton>
          <IconButton label="History" active={panel === "history"} onClick={() => openPanel("history")}><History size={17} /></IconButton>
          <IconButton label="Bookmarks" active={panel === "bookmarks"} onClick={() => openPanel("bookmarks")}><Bookmark size={16} /></IconButton>
          <IconButton label="Themes" active={panel === "themes"} onClick={() => openPanel("themes")}><Palette size={17} /></IconButton>
          <span className="footer-spacer" />
          <IconButton label="Settings" active={panel === "settings"} onClick={() => openPanel("settings")}><Settings size={17} /></IconButton>
        </div>
      </aside>

      <section className="browser-main">
        <div className="chrome">
          {showHorizontalTabs && layoutMode !== "full-view" && (
            <div className="tab-row" aria-label="Horizontal tabs">
              <div className="tab-strip">
                <AnimatePresence initial={false}>
                  {tabs.map((tab) => tabItem(tab, true))}
                </AnimatePresence>
              </div>
              <IconButton label="New tab" onClick={createTab} className="top-new-tab"><Plus size={16} /></IconButton>
            </div>
          )}
          {layoutMode === "top-url" && (
            <div className="toolbar">
              <div className="navigation-buttons">
                <IconButton label="Back" onClick={() => isTauri() && void perform(() => invoke("go_back"))}><ArrowLeft size={16} /></IconButton>
                <IconButton label="Forward" onClick={() => isTauri() && void perform(() => invoke("go_forward"))}><ArrowRight size={16} /></IconButton>
                <IconButton label="Reload" onClick={() => isTauri() && void perform(() => invoke("reload"))}><RotateCw size={15} /></IconButton>
              </div>
              {addressBar()}
              <div className="toolbar-actions">
                <IconButton label="Toggle split view" active={splitView} onClick={toggleSplit}><Columns2 size={16} /></IconButton>
                <IconButton label={isBookmarked ? "Remove bookmark" : "Bookmark page"} active={isBookmarked} disabled={!activeUrl} onClick={() => void toggleBookmark()}>
                  <Bookmark size={16} fill={isBookmarked ? "currentColor" : "none"} />
                </IconButton>
                <IconButton
                  label="Enter full view"
                  onClick={() => setLayoutMode("full-view")}
                >
                  <Maximize2 size={16} />
                </IconButton>
              </div>
            </div>
          )}
          {layoutMode === "sidebar-url" && showHorizontalTabs && (
            <span className="secondary-tabs-label">Vertical tabs stay in the sidebar</span>
          )}
        </div>
        <div className="content-area">
          {renderMainPanel()}
        </div>
      </section>

      <AnimatePresence>
        {error && (
          <motion.div
            className="error-toast"
            role="alert"
            initial={{ opacity: 0, y: 12, scale: 0.98 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 8 }}
          >
            <span>{error}</span>
            <button type="button" aria-label="Dismiss error" onClick={() => dispatch(setError(null))}><X size={15} /></button>
          </motion.div>
        )}
      </AnimatePresence>
    </main>
  );
}
