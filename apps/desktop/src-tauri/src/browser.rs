use std::sync::{
    Mutex,
    atomic::{AtomicU64, Ordering},
};

use serde::{Deserialize, Serialize};
use tauri::{
    App, AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, Rect, State, Webview, Window,
    WindowEvent,
    webview::{PageLoadEvent, WebviewBuilder},
};
use url::Url;

use crate::storage::{Bookmark, BrowserRepository, HistoryEntry, SqliteBrowserRepository};

const CHROME_LABEL: &str = "main";
const SIDEBAR_WIDTH: f64 = 216.0;
const COLLAPSED_SIDEBAR_WIDTH: f64 = 64.0;
const TOP_URL_HEIGHT_WITH_HORIZONTAL_TABS: f64 = 106.0;
const TOP_URL_HEIGHT_WITHOUT_HORIZONTAL_TABS: f64 = 63.0;
const SIDEBAR_URL_HEIGHT_WITH_HORIZONTAL_TABS: f64 = 54.0;
const SPLIT_GUTTER: f64 = 8.0;
const FULL_VIEW_SHORTCUT_SCRIPT: &str = r#"(() => {
    if (window.__aeroFullViewHandler) {
        window.__aeroFullView = true;
        return;
    }
    window.__aeroFullView = true;
    window.__aeroFullViewHandler = (event) => {
        if (window.__aeroFullView && event.key === "Escape") {
            event.preventDefault();
            window.location.href = "aero-internal://exit-full-view";
        }
    };
    window.addEventListener("keydown", window.__aeroFullViewHandler, true);
})()"#;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Tab {
    pub id: String,
    pub title: String,
    pub url: String,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum BrowserPanel {
    Home,
    History,
    Bookmarks,
    Themes,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BrowserLayoutMode {
    FullView,
    TopUrl,
    SidebarUrl,
}

struct BrowserData {
    tabs: Vec<Tab>,
    active_id: Option<String>,
    split_pair: Option<(String, String)>,
    panel: BrowserPanel,
    show_horizontal_tabs: bool,
    layout_mode: BrowserLayoutMode,
    sidebar_collapsed: bool,
}

pub struct BrowserState {
    data: Mutex<BrowserData>,
    next_tab_id: AtomicU64,
    repository: Box<dyn BrowserRepository>,
}

impl BrowserState {
    fn new(repository: Box<dyn BrowserRepository>) -> Self {
        Self {
            data: Mutex::new(BrowserData {
                tabs: Vec::new(),
                active_id: None,
                split_pair: None,
                panel: BrowserPanel::Home,
                show_horizontal_tabs: false,
                layout_mode: BrowserLayoutMode::TopUrl,
                sidebar_collapsed: false,
            }),
            next_tab_id: AtomicU64::new(1),
            repository,
        }
    }

    fn tabs(&self) -> Result<Vec<Tab>, String> {
        self.data
            .lock()
            .map(|data| data.tabs.clone())
            .map_err(|_| "The browser tab state is unavailable.".to_owned())
    }

    fn active_tab(&self) -> Result<Tab, String> {
        let data = self
            .data
            .lock()
            .map_err(|_| "The browser tab state is unavailable.".to_owned())?;
        let active_id = data
            .active_id
            .as_ref()
            .ok_or_else(|| "There is no active browser tab.".to_owned())?;
        data.tabs
            .iter()
            .find(|tab| &tab.id == active_id)
            .cloned()
            .ok_or_else(|| "The active browser tab no longer exists.".to_owned())
    }

    fn split_pair(&self) -> Result<Option<(String, String)>, String> {
        self.data
            .lock()
            .map(|data| data.split_pair.clone())
            .map_err(|_| "The browser tab state is unavailable.".to_owned())
    }

    fn layout_webviews(&self, app: &AppHandle, width: f64, height: f64) -> Result<(), String> {
        let (tabs, active_id, split_pair, panel, page_origin) = {
            let data = self
                .data
                .lock()
                .map_err(|_| "The browser tab state is unavailable.".to_owned())?;
            (
                data.tabs.clone(),
                data.active_id.clone(),
                data.split_pair.clone(),
                data.panel.clone(),
                page_origin(
                    data.layout_mode,
                    data.sidebar_collapsed,
                    data.show_horizontal_tabs,
                ),
            )
        };
        let (page_left, page_top) = page_origin;
        let full_bounds = page_bounds(page_left, page_top, width - page_left, height)?;
        let [(left_x, pane_width), (right_x, _)] = split_geometry(width, page_left);
        let left_bounds = page_bounds(left_x, page_top, pane_width, height)?;
        let right_bounds = page_bounds(right_x, page_top, pane_width, height)?;

        for tab in tabs {
            let Some(view) = app.get_webview(&page_label(&tab.id)) else {
                continue;
            };
            if panel != BrowserPanel::Home {
                view.hide()
                    .map_err(|error| format!("Could not hide a browser tab: {error}"))?;
                continue;
            }

            match split_pair.as_ref() {
                Some((left_id, right_id)) if &tab.id == left_id => {
                    view.set_bounds(left_bounds).map_err(|error| {
                        format!("Could not lay out the left browser pane: {error}")
                    })?;
                    view.show().map_err(|error| {
                        format!("Could not show the left browser pane: {error}")
                    })?;
                }
                Some((_, right_id)) if &tab.id == right_id => {
                    view.set_bounds(right_bounds).map_err(|error| {
                        format!("Could not lay out the right browser pane: {error}")
                    })?;
                    view.show().map_err(|error| {
                        format!("Could not show the right browser pane: {error}")
                    })?;
                }
                _ if active_id.as_deref() == Some(tab.id.as_str()) && !tab.url.is_empty() => {
                    view.set_bounds(full_bounds).map_err(|error| {
                        format!("Could not lay out the active browser tab: {error}")
                    })?;
                    view.show().map_err(|error| {
                        format!("Could not show the active browser tab: {error}")
                    })?;
                }
                _ => {
                    view.hide().map_err(|error| {
                        format!("Could not hide an inactive browser tab: {error}")
                    })?;
                }
            }
        }
        Ok(())
    }

    fn set_horizontal_tabs(
        &self,
        app: &AppHandle,
        window: &Window,
        enabled: bool,
    ) -> Result<bool, String> {
        {
            let mut data = self
                .data
                .lock()
                .map_err(|_| "The browser tab state is unavailable.".to_owned())?;
            data.show_horizontal_tabs = enabled;
        }
        self.layout_for_window(app, window)?;
        Ok(enabled)
    }

    fn set_browser_layout(
        &self,
        app: &AppHandle,
        window: &Window,
        mode: BrowserLayoutMode,
        sidebar_collapsed: bool,
    ) -> Result<(), String> {
        {
            let mut data = self
                .data
                .lock()
                .map_err(|_| "The browser tab state is unavailable.".to_owned())?;
            data.layout_mode = mode;
            data.sidebar_collapsed = sidebar_collapsed;
            if mode == BrowserLayoutMode::FullView {
                data.panel = BrowserPanel::Home;
            }
        }
        self.layout_for_window(app, window)?;

        if let Some(active_id) = self
            .data
            .lock()
            .map_err(|_| "The browser tab state is unavailable.".to_owned())?
            .active_id
            .clone()
        {
            if let Some(view) = app.get_webview(&page_label(&active_id)) {
                let script = if mode == BrowserLayoutMode::FullView {
                    FULL_VIEW_SHORTCUT_SCRIPT
                } else {
                    "window.__aeroFullView = false;"
                };
                view.eval(script).map_err(|error| {
                    format!("Could not update full-view keyboard controls: {error}")
                })?;
            }
        }
        Ok(())
    }

    fn exit_full_view(&self, app: &AppHandle) -> Result<(), String> {
        let sidebar_collapsed = self
            .data
            .lock()
            .map_err(|_| "The browser tab state is unavailable.".to_owned())?
            .sidebar_collapsed;
        let window = app
            .get_window("main")
            .ok_or_else(|| "The browser window is unavailable.".to_owned())?;
        self.set_browser_layout(app, &window, BrowserLayoutMode::TopUrl, sidebar_collapsed)?;
        app.emit_to(CHROME_LABEL, "browser://layout-mode-changed", "top-url")
            .map_err(|error| format!("Could not restore the browser controls: {error}"))
    }

    fn toggle_split_view(&self, app: &AppHandle, window: &Window) -> Result<bool, String> {
        let enabled = {
            let mut data = self
                .data
                .lock()
                .map_err(|_| "The browser tab state is unavailable.".to_owned())?;
            if data.split_pair.is_some() {
                data.split_pair = None;
                false
            } else {
                let pair = pair_tabs(&data.tabs, data.active_id.as_deref())?;
                data.split_pair = Some(pair);
                data.panel = BrowserPanel::Home;
                true
            }
        };
        self.layout_for_window(app, window)?;
        self.publish_tabs(app);
        self.publish_split_view(app, enabled);
        Ok(enabled)
    }

    fn layout_for_window(&self, app: &AppHandle, window: &Window) -> Result<(), String> {
        let size = window
            .inner_size()
            .map_err(|error| format!("Could not read the browser window size: {error}"))?
            .to_logical::<f64>(
                window
                    .scale_factor()
                    .map_err(|error| format!("Could not read the window scale: {error}"))?,
            );
        self.layout_webviews(app, size.width, size.height)
    }

    fn create_tab(
        &self,
        app: &AppHandle,
        window: &Window,
        initial_url: Option<Url>,
    ) -> Result<Tab, String> {
        let id = self.next_tab_id.fetch_add(1, Ordering::Relaxed).to_string();
        let label = page_label(&id);
        let url = initial_url
            .unwrap_or_else(|| Url::parse("about:blank").expect("about:blank is a valid URL"));
        let tab = Tab {
            id: id.clone(),
            title: if url.as_str() == "about:blank" {
                "New tab".to_owned()
            } else {
                title_from_url(&url)
            },
            url: if url.as_str() == "about:blank" {
                String::new()
            } else {
                url.to_string()
            },
            active: false,
        };

        {
            let mut data = self
                .data
                .lock()
                .map_err(|_| "The browser tab state is unavailable.".to_owned())?;
            data.tabs.push(tab.clone());
        }

        let navigation_app = app.clone();
        let navigation_id = id.clone();
        let load_app = app.clone();
        let load_id = id.clone();
        let title_app = app.clone();
        let title_id = id.clone();
        let builder = WebviewBuilder::new(label.clone(), tauri::WebviewUrl::External(url.clone()))
            .on_navigation(move |next_url| {
                if next_url.scheme() == "aero-internal"
                    && next_url.host_str() == Some("exit-full-view")
                {
                    if let Err(error) = navigation_app
                        .state::<BrowserState>()
                        .exit_full_view(&navigation_app)
                    {
                        report_error(&navigation_app, error);
                    }
                    return false;
                }
                if !is_allowed_page_url(next_url) {
                    return false;
                }
                if let Err(error) = navigation_app
                    .state::<BrowserState>()
                    .update_url(&navigation_id, next_url)
                {
                    report_error(&navigation_app, error);
                } else {
                    navigation_app
                        .state::<BrowserState>()
                        .publish_tabs(&navigation_app);
                }
                true
            })
            .on_page_load(move |webview, payload| {
                if payload.event() != PageLoadEvent::Finished
                    || payload.url().as_str() == "about:blank"
                {
                    return;
                }
                let url = payload.url().clone();
                let title = title_from_url(&url);
                let state = load_app.state::<BrowserState>();
                if let Err(error) = state.repository.record_visit(&title, url.as_str()) {
                    report_error(&load_app, error);
                }
                if let Err(error) = state.update_url(&load_id, &url) {
                    report_error(&load_app, error);
                } else {
                    state.publish_tabs(&load_app);
                }
                let full_view = match state.data.lock() {
                    Ok(data) => data.layout_mode == BrowserLayoutMode::FullView,
                    Err(_) => {
                        report_error(
                            &load_app,
                            "The browser tab state is unavailable.".to_owned(),
                        );
                        false
                    }
                };
                if full_view && let Err(error) = webview.eval(FULL_VIEW_SHORTCUT_SCRIPT) {
                    report_error(
                        &load_app,
                        format!("Could not enable the full-view Escape shortcut: {error}"),
                    );
                }
            })
            .on_document_title_changed(move |_, title| {
                let state = title_app.state::<BrowserState>();
                if let Err(error) = state.update_title(&title_id, title) {
                    report_error(&title_app, error);
                } else {
                    state.publish_tabs(&title_app);
                }
            });

        let page_origin = {
            let data = self
                .data
                .lock()
                .map_err(|_| "The browser tab state is unavailable.".to_owned())?;
            page_origin(
                data.layout_mode,
                data.sidebar_collapsed,
                data.show_horizontal_tabs,
            )
        };
        let (position, size) = page_geometry(window, page_origin)?;
        let webview = match window.add_child(builder, position, size) {
            Ok(webview) => webview,
            Err(error) => {
                self.remove_tab_metadata(&id)?;
                return Err(format!("Could not create the native browser tab: {error}"));
            }
        };

        if tab.url.is_empty() {
            webview
                .hide()
                .map_err(|error| format!("Could not hide the blank browser tab: {error}"))?;
        }

        let (previous_ids, split_was_active) = {
            let mut data = self
                .data
                .lock()
                .map_err(|_| "The browser tab state is unavailable.".to_owned())?;
            let mut previous_ids = data
                .split_pair
                .take()
                .map(|(left, right)| vec![left, right])
                .unwrap_or_default();
            if let Some(active_id) = data.active_id.clone()
                && !previous_ids.contains(&active_id)
            {
                previous_ids.push(active_id);
            }
            for existing in &mut data.tabs {
                existing.active = existing.id == id;
            }
            data.active_id = Some(id.clone());
            data.panel = BrowserPanel::Home;
            let split_was_active = previous_ids.len() > 1;
            (previous_ids, split_was_active)
        };

        for previous_id in previous_ids {
            if let Some(previous_view) = app.get_webview(&page_label(&previous_id)) {
                previous_view
                    .hide()
                    .map_err(|error| format!("Could not switch browser tabs: {error}"))?;
            }
        }

        self.layout_for_window(app, window)?;
        if split_was_active {
            self.publish_split_view(app, false);
        }
        self.publish_tabs(app);
        self.active_tab()
    }

    fn activate_tab(&self, app: &AppHandle, id: &str) -> Result<(), String> {
        let split_was_active = {
            let mut data = self
                .data
                .lock()
                .map_err(|_| "The browser tab state is unavailable.".to_owned())?;
            if !data.tabs.iter().any(|tab| tab.id == id) {
                return Err("That browser tab no longer exists.".to_owned());
            }
            let split_was_active = data.split_pair.is_some();
            if let Some((left_id, right_id)) = data.split_pair.clone() {
                if id == left_id || id == right_id {
                    data.active_id = Some(id.to_owned());
                } else if data.active_id.as_deref() == Some(left_id.as_str()) {
                    data.split_pair = Some((id.to_owned(), right_id));
                    data.active_id = Some(id.to_owned());
                } else {
                    data.split_pair = Some((left_id, id.to_owned()));
                    data.active_id = Some(id.to_owned());
                }
            } else {
                data.active_id = Some(id.to_owned());
            }
            let active_id = data.active_id.clone();
            for tab in &mut data.tabs {
                tab.active = active_id.as_deref() == Some(tab.id.as_str());
            }
            data.panel = BrowserPanel::Home;
            split_was_active
        };

        let window = app
            .get_window("main")
            .ok_or_else(|| "The browser window is unavailable.".to_owned())?;
        self.layout_for_window(app, &window)?;
        if split_was_active {
            self.publish_split_view(app, true);
        }
        self.publish_tabs(app);
        Ok(())
    }

    fn close_tab(&self, app: &AppHandle, window: &Window, id: &str) -> Result<(), String> {
        let view = app
            .get_webview(&page_label(id))
            .ok_or_else(|| "The native browser tab is unavailable.".to_owned())?;
        view.close()
            .map_err(|error| format!("Could not close the browser tab: {error}"))?;

        let (split_was_active, no_tabs_left) = {
            let mut data = self
                .data
                .lock()
                .map_err(|_| "The browser tab state is unavailable.".to_owned())?;
            let index = data
                .tabs
                .iter()
                .position(|tab| tab.id == id)
                .ok_or_else(|| "That browser tab no longer exists.".to_owned())?;
            let was_active = data.active_id.as_deref() == Some(id);
            let split_was_active = data
                .split_pair
                .as_ref()
                .is_some_and(|(left_id, right_id)| left_id == id || right_id == id);
            if split_was_active {
                data.split_pair = None;
            }
            data.tabs.retain(|tab| tab.id != id);
            let replacement_id = if was_active || split_was_active {
                data.tabs
                    .get(index.min(data.tabs.len().saturating_sub(1)))
                    .map(|tab| tab.id.clone())
            } else {
                data.active_id.clone()
            };
            data.active_id = replacement_id.clone();
            let active_id = data.active_id.clone();
            for tab in &mut data.tabs {
                tab.active = Some(tab.id.as_str()) == active_id.as_deref();
            }
            data.panel = BrowserPanel::Home;
            (split_was_active, data.tabs.is_empty())
        };

        if no_tabs_left {
            self.create_tab(app, window, None)?;
            return Ok(());
        }
        self.layout_for_window(app, window)?;
        if split_was_active {
            self.publish_split_view(app, false);
        }
        self.publish_tabs(app);
        Ok(())
    }

    fn show_active_tab(&self, app: &AppHandle) -> Result<(), String> {
        let window = app
            .get_window("main")
            .ok_or_else(|| "The browser window is unavailable.".to_owned())?;
        self.layout_for_window(app, &window)
    }

    fn set_panel(&self, app: &AppHandle, panel: BrowserPanel) -> Result<(), String> {
        {
            let mut data = self
                .data
                .lock()
                .map_err(|_| "The browser tab state is unavailable.".to_owned())?;
            data.panel = panel;
        }
        self.show_active_tab(app)?;
        self.publish_tabs(app);
        Ok(())
    }

    fn close_panel(&self, app: &AppHandle) -> Result<(), String> {
        {
            let mut data = self
                .data
                .lock()
                .map_err(|_| "The browser tab state is unavailable.".to_owned())?;
            data.panel = BrowserPanel::Home;
        }
        self.show_active_tab(app)?;
        self.publish_tabs(app);
        Ok(())
    }

    fn update_url(&self, id: &str, url: &Url) -> Result<(), String> {
        let mut data = self
            .data
            .lock()
            .map_err(|_| "The browser tab state is unavailable.".to_owned())?;
        let tab = data
            .tabs
            .iter_mut()
            .find(|tab| tab.id == id)
            .ok_or_else(|| "The browser tab no longer exists.".to_owned())?;
        tab.url = if url.as_str() == "about:blank" {
            String::new()
        } else {
            url.to_string()
        };
        if tab.title == "New tab" {
            tab.title = title_from_url(url);
        }
        Ok(())
    }

    fn update_title(&self, id: &str, title: String) -> Result<(), String> {
        let mut data = self
            .data
            .lock()
            .map_err(|_| "The browser tab state is unavailable.".to_owned())?;
        let tab = data
            .tabs
            .iter_mut()
            .find(|tab| tab.id == id)
            .ok_or_else(|| "The browser tab no longer exists.".to_owned())?;
        if !title.trim().is_empty() {
            tab.title = title;
        }
        Ok(())
    }

    fn remove_tab_metadata(&self, id: &str) -> Result<(), String> {
        let mut data = self
            .data
            .lock()
            .map_err(|_| "The browser tab state is unavailable.".to_owned())?;
        data.tabs.retain(|tab| tab.id != id);
        Ok(())
    }

    fn publish_tabs(&self, app: &AppHandle) {
        match self.tabs() {
            Ok(tabs) => {
                if let Err(error) = app.emit_to(CHROME_LABEL, "browser://tabs-changed", tabs) {
                    eprintln!("Could not update browser chrome: {error}");
                }
            }
            Err(error) => report_error(app, error),
        }
    }

    fn publish_split_view(&self, app: &AppHandle, enabled: bool) {
        if let Err(error) = app.emit_to(CHROME_LABEL, "browser://split-changed", enabled) {
            eprintln!("Could not update split-view state: {error}");
        }
    }
}

pub fn initialize(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    let data_dir = app.path().app_data_dir()?;
    std::fs::create_dir_all(&data_dir)?;
    let repository = SqliteBrowserRepository::open(&data_dir.join("browser.sqlite3"))
        .map_err(std::io::Error::other)?;
    app.manage(BrowserState::new(Box::new(repository)));

    let window = app
        .get_window("main")
        .ok_or("The configured Aero Browser window is unavailable.")?;

    let app_handle = app.handle().clone();
    app.state::<BrowserState>()
        .create_tab(&app_handle, &window, None)
        .map_err(std::io::Error::other)?;

    let resize_window = window.clone();
    window.on_window_event(move |event| {
        if let WindowEvent::Resized(size) = event {
            match resize_window.scale_factor() {
                Ok(scale_factor) => {
                    let logical_size = size.to_logical::<f64>(scale_factor);
                    if let Err(error) =
                        resize_page_views(&app_handle, logical_size.width, logical_size.height)
                    {
                        report_error(&app_handle, error);
                    }
                }
                Err(error) => report_error(
                    &app_handle,
                    format!("Could not read the window scale: {error}"),
                ),
            }
        }
    });

    Ok(())
}

fn resize_page_views(app: &AppHandle, width: f64, height: f64) -> Result<(), String> {
    app.state::<BrowserState>()
        .layout_webviews(app, width, height)
}

fn page_geometry(
    window: &Window,
    origin: (f64, f64),
) -> Result<(LogicalPosition<f64>, LogicalSize<f64>), String> {
    let logical_size = window
        .inner_size()
        .map_err(|error| format!("Could not read the browser window size: {error}"))?
        .to_logical::<f64>(
            window
                .scale_factor()
                .map_err(|error| format!("Could not read the window scale: {error}"))?,
        );
    let (page_left, page_top) = origin;
    Ok((
        LogicalPosition::new(page_left, page_top),
        LogicalSize::new(
            (logical_size.width - page_left).max(1.0),
            (logical_size.height - page_top).max(1.0),
        ),
    ))
}

fn page_bounds(x: f64, y: f64, width: f64, height: f64) -> Result<Rect, String> {
    let position = LogicalPosition::new(x, y);
    let size = LogicalSize::new(width.max(1.0), (height - y).max(1.0));
    Ok(Rect {
        position: position.into(),
        size: size.into(),
    })
}

fn page_origin(
    mode: BrowserLayoutMode,
    sidebar_collapsed: bool,
    show_horizontal_tabs: bool,
) -> (f64, f64) {
    match mode {
        BrowserLayoutMode::FullView => (0.0, 0.0),
        BrowserLayoutMode::TopUrl => (
            SIDEBAR_WIDTH,
            if show_horizontal_tabs {
                TOP_URL_HEIGHT_WITH_HORIZONTAL_TABS
            } else {
                TOP_URL_HEIGHT_WITHOUT_HORIZONTAL_TABS
            },
        ),
        BrowserLayoutMode::SidebarUrl => (
            if sidebar_collapsed {
                COLLAPSED_SIDEBAR_WIDTH
            } else {
                SIDEBAR_WIDTH
            },
            if show_horizontal_tabs {
                SIDEBAR_URL_HEIGHT_WITH_HORIZONTAL_TABS
            } else {
                0.0
            },
        ),
    }
}

fn split_geometry(width: f64, page_left: f64) -> [(f64, f64); 2] {
    let pane_width = ((width - page_left - SPLIT_GUTTER) / 2.0).max(1.0);
    [
        (page_left, pane_width),
        (page_left + pane_width + SPLIT_GUTTER, pane_width),
    ]
}

fn pair_tabs(tabs: &[Tab], active_id: Option<&str>) -> Result<(String, String), String> {
    if tabs.len() < 2 {
        return Err("Open another tab before enabling split view.".to_owned());
    }
    let left_id = active_id
        .filter(|active_id| tabs.iter().any(|tab| tab.id == *active_id))
        .map(str::to_owned)
        .unwrap_or_else(|| tabs[0].id.clone());
    let right_id = tabs
        .iter()
        .rev()
        .find(|tab| tab.id != left_id)
        .map(|tab| tab.id.clone())
        .ok_or_else(|| "Open another tab before enabling split view.".to_owned())?;
    Ok((left_id, right_id))
}

fn page_label(id: &str) -> String {
    format!("browser-page-{id}")
}

fn is_allowed_page_url(url: &Url) -> bool {
    url.as_str() == "about:blank"
        || (matches!(url.scheme(), "http" | "https") && url.host_str().is_some())
}

fn title_from_url(url: &Url) -> String {
    url.host_str()
        .map(str::to_owned)
        .unwrap_or_else(|| "New tab".to_owned())
}

fn require_chrome(caller: &Webview) -> Result<(), String> {
    if caller.label() == CHROME_LABEL {
        Ok(())
    } else {
        Err("Browser commands are only available to the trusted browser chrome.".to_owned())
    }
}

fn report_error(app: &AppHandle, message: String) {
    if let Err(error) = app.emit_to(CHROME_LABEL, "browser://error", message) {
        eprintln!("Browser operation failed and chrome could not be notified: {error}");
    }
}

fn active_page(app: &AppHandle, state: &BrowserState) -> Result<Webview, String> {
    let tab = state.active_tab()?;
    app.get_webview(&page_label(&tab.id))
        .ok_or_else(|| "The active native browser tab is unavailable.".to_owned())
}

fn resolve_address(address: &str) -> Result<Url, String> {
    let address = address.trim();
    if address.is_empty() {
        return Err("Enter a web address or search term.".to_owned());
    }
    if address.eq_ignore_ascii_case("about:blank") {
        return Url::parse("about:blank").map_err(|error| error.to_string());
    }

    if let Some((scheme, _)) = address.split_once(':')
        && matches!(
            scheme.to_ascii_lowercase().as_str(),
            "javascript" | "data" | "file" | "tauri"
        )
    {
        return Err("Only web addresses using HTTP or HTTPS are allowed.".to_owned());
    }

    if address.contains(char::is_whitespace) {
        let query = url::form_urlencoded::byte_serialize(address.as_bytes()).collect::<String>();
        return Url::parse(&format!("https://www.google.com/search?q={query}"))
            .map_err(|error| format!("Could not create a search URL: {error}"));
    }

    let candidate = if address.starts_with("http://") || address.starts_with("https://") {
        address.to_owned()
    } else {
        format!("https://{address}")
    };
    let url = Url::parse(&candidate).map_err(|error| format!("Invalid web address: {error}"))?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err("Only web addresses using HTTP or HTTPS are allowed.".to_owned());
    }
    Ok(url)
}

#[tauri::command]
pub fn list_tabs(caller: Webview, state: State<'_, BrowserState>) -> Result<Vec<Tab>, String> {
    require_chrome(&caller)?;
    state.tabs()
}

#[tauri::command]
pub fn create_tab(
    caller: Webview,
    app: AppHandle,
    state: State<'_, BrowserState>,
) -> Result<Tab, String> {
    require_chrome(&caller)?;
    let window = app
        .get_window("main")
        .ok_or_else(|| "The browser window is unavailable.".to_owned())?;
    state.create_tab(&app, &window, None)
}

#[tauri::command]
pub fn activate_tab(
    caller: Webview,
    app: AppHandle,
    state: State<'_, BrowserState>,
    id: String,
) -> Result<(), String> {
    require_chrome(&caller)?;
    state.activate_tab(&app, &id)
}

#[tauri::command]
pub fn close_tab(
    caller: Webview,
    app: AppHandle,
    state: State<'_, BrowserState>,
    id: String,
) -> Result<(), String> {
    require_chrome(&caller)?;
    let window = app
        .get_window("main")
        .ok_or_else(|| "The browser window is unavailable.".to_owned())?;
    state.close_tab(&app, &window, &id)
}

#[tauri::command]
pub fn navigate(
    caller: Webview,
    app: AppHandle,
    state: State<'_, BrowserState>,
    address: String,
) -> Result<(), String> {
    require_chrome(&caller)?;
    let url = resolve_address(&address)?;
    let active_tab = state.active_tab()?;
    let view = active_page(&app, &state)?;
    {
        let mut data = state
            .data
            .lock()
            .map_err(|_| "The browser tab state is unavailable.".to_owned())?;
        data.panel = BrowserPanel::Home;
    }
    let window = app
        .get_window("main")
        .ok_or_else(|| "The browser window is unavailable.".to_owned())?;
    state.layout_for_window(&app, &window)?;
    if active_tab.url.is_empty() {
        view.show()
            .map_err(|error| format!("Could not show the browser page: {error}"))?;
    }
    view.navigate(url)
        .map_err(|error| format!("Could not navigate to the web address: {error}"))
}

#[tauri::command]
pub fn go_back(
    caller: Webview,
    app: AppHandle,
    state: State<'_, BrowserState>,
) -> Result<(), String> {
    require_chrome(&caller)?;
    active_page(&app, &state)?
        .eval("history.back()")
        .map_err(|error| format!("Could not go back: {error}"))
}

#[tauri::command]
pub fn go_forward(
    caller: Webview,
    app: AppHandle,
    state: State<'_, BrowserState>,
) -> Result<(), String> {
    require_chrome(&caller)?;
    active_page(&app, &state)?
        .eval("history.forward()")
        .map_err(|error| format!("Could not go forward: {error}"))
}

#[tauri::command]
pub fn reload(
    caller: Webview,
    app: AppHandle,
    state: State<'_, BrowserState>,
) -> Result<(), String> {
    require_chrome(&caller)?;
    active_page(&app, &state)?
        .eval("location.reload()")
        .map_err(|error| format!("Could not reload the page: {error}"))
}

#[tauri::command]
pub fn open_panel(
    caller: Webview,
    app: AppHandle,
    state: State<'_, BrowserState>,
    panel: String,
) -> Result<(), String> {
    require_chrome(&caller)?;
    let panel = match panel.as_str() {
        "home" => BrowserPanel::Home,
        "history" => BrowserPanel::History,
        "bookmarks" => BrowserPanel::Bookmarks,
        "themes" => BrowserPanel::Themes,
        "settings" => BrowserPanel::Settings,
        _ => return Err("That browser panel is not available.".to_owned()),
    };
    state.set_panel(&app, panel)
}

#[tauri::command]
pub fn close_panel(
    caller: Webview,
    app: AppHandle,
    state: State<'_, BrowserState>,
) -> Result<(), String> {
    require_chrome(&caller)?;
    state.close_panel(&app)
}

#[tauri::command]
pub fn list_history(
    caller: Webview,
    state: State<'_, BrowserState>,
) -> Result<Vec<HistoryEntry>, String> {
    require_chrome(&caller)?;
    state.repository.history()
}

#[tauri::command]
pub fn list_bookmarks(
    caller: Webview,
    state: State<'_, BrowserState>,
) -> Result<Vec<Bookmark>, String> {
    require_chrome(&caller)?;
    state.repository.bookmarks()
}

#[tauri::command]
pub fn add_bookmark(
    caller: Webview,
    state: State<'_, BrowserState>,
    title: String,
    url: String,
) -> Result<Bookmark, String> {
    require_chrome(&caller)?;
    let normalized_url = resolve_address(&url)?;
    if !matches!(normalized_url.scheme(), "http" | "https") {
        return Err("Only HTTP and HTTPS pages can be bookmarked.".to_owned());
    }
    state
        .repository
        .add_bookmark(&title, normalized_url.as_str())
}

#[tauri::command]
pub fn remove_bookmark(
    caller: Webview,
    state: State<'_, BrowserState>,
    id: i64,
) -> Result<(), String> {
    require_chrome(&caller)?;
    state.repository.remove_bookmark(id)
}

#[tauri::command]
pub fn toggle_split_view(
    caller: Webview,
    app: AppHandle,
    state: State<'_, BrowserState>,
) -> Result<bool, String> {
    require_chrome(&caller)?;
    let window = app
        .get_window("main")
        .ok_or_else(|| "The browser window is unavailable.".to_owned())?;
    state.toggle_split_view(&app, &window)
}

#[tauri::command]
pub fn is_split_view(caller: Webview, state: State<'_, BrowserState>) -> Result<bool, String> {
    require_chrome(&caller)?;
    Ok(state.split_pair()?.is_some())
}

#[tauri::command]
pub fn set_horizontal_tabs(
    caller: Webview,
    app: AppHandle,
    state: State<'_, BrowserState>,
    enabled: bool,
) -> Result<bool, String> {
    require_chrome(&caller)?;
    let window = app
        .get_window("main")
        .ok_or_else(|| "The browser window is unavailable.".to_owned())?;
    state.set_horizontal_tabs(&app, &window, enabled)
}

#[tauri::command]
pub fn set_browser_layout(
    caller: Webview,
    app: AppHandle,
    state: State<'_, BrowserState>,
    mode: String,
    sidebar_collapsed: bool,
) -> Result<(), String> {
    require_chrome(&caller)?;
    let mode = match mode.as_str() {
        "full-view" => BrowserLayoutMode::FullView,
        "top-url" => BrowserLayoutMode::TopUrl,
        "sidebar-url" => BrowserLayoutMode::SidebarUrl,
        _ => return Err("That browser layout is not available.".to_owned()),
    };
    let window = app
        .get_window("main")
        .ok_or_else(|| "The browser window is unavailable.".to_owned())?;
    state.set_browser_layout(&app, &window, mode, sidebar_collapsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn browser_layouts_place_content_after_only_the_visible_chrome() {
        assert_eq!(
            page_origin(BrowserLayoutMode::FullView, false, false),
            (0.0, 0.0)
        );
        assert_eq!(
            page_origin(BrowserLayoutMode::TopUrl, false, false),
            (SIDEBAR_WIDTH, TOP_URL_HEIGHT_WITHOUT_HORIZONTAL_TABS)
        );
        assert_eq!(
            page_origin(BrowserLayoutMode::TopUrl, false, true),
            (SIDEBAR_WIDTH, TOP_URL_HEIGHT_WITH_HORIZONTAL_TABS)
        );
        assert_eq!(
            page_origin(BrowserLayoutMode::SidebarUrl, false, false),
            (SIDEBAR_WIDTH, 0.0)
        );
        assert_eq!(
            page_origin(BrowserLayoutMode::SidebarUrl, true, false),
            (COLLAPSED_SIDEBAR_WIDTH, 0.0)
        );
        assert_eq!(
            page_origin(BrowserLayoutMode::SidebarUrl, false, true),
            (SIDEBAR_WIDTH, SIDEBAR_URL_HEIGHT_WITH_HORIZONTAL_TABS)
        );
    }

    #[test]
    fn address_input_resolves_websites_and_search_terms() {
        assert_eq!(
            resolve_address("example.com").unwrap().as_str(),
            "https://example.com/"
        );
        assert_eq!(
            resolve_address("aero browser").unwrap().as_str(),
            "https://www.google.com/search?q=aero+browser"
        );
    }

    #[test]
    fn address_input_rejects_privileged_schemes() {
        for value in [
            "javascript:alert(1)",
            "data:text/html,hi",
            "file:///C:/Windows/win.ini",
            "tauri://localhost",
        ] {
            assert!(
                resolve_address(value).is_err(),
                "{value} should be rejected"
            );
        }
    }

    #[test]
    fn split_view_requires_two_tabs_and_pairs_active_with_latest_other_tab() {
        let first = Tab {
            id: "1".to_owned(),
            title: "First".to_owned(),
            url: "https://first.example".to_owned(),
            active: false,
        };
        assert!(pair_tabs(std::slice::from_ref(&first), Some("1")).is_err());

        let second = Tab {
            id: "2".to_owned(),
            title: "Second".to_owned(),
            url: "https://second.example".to_owned(),
            active: true,
        };
        let third = Tab {
            id: "3".to_owned(),
            title: "Third".to_owned(),
            url: "https://third.example".to_owned(),
            active: false,
        };

        assert_eq!(
            pair_tabs(&[first, second, third], Some("2")).unwrap(),
            ("2".to_owned(), "3".to_owned())
        );
    }

    #[test]
    fn split_geometry_places_equal_native_panes_after_the_sidebar() {
        let [(left_x, left_width), (right_x, right_width)] = split_geometry(1280.0, SIDEBAR_WIDTH);
        assert_eq!(left_x, SIDEBAR_WIDTH);
        assert_eq!(left_width, right_width);
        assert_eq!(right_x, left_x + left_width + SPLIT_GUTTER);
    }
}
