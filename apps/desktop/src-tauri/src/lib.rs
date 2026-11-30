mod browser;
mod storage;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| browser::initialize(app))
        .invoke_handler(tauri::generate_handler![
            browser::list_tabs,
            browser::create_tab,
            browser::activate_tab,
            browser::close_tab,
            browser::navigate,
            browser::go_back,
            browser::go_forward,
            browser::reload,
            browser::open_panel,
            browser::close_panel,
            browser::list_history,
            browser::list_bookmarks,
            browser::add_bookmark,
            browser::remove_bookmark,
            browser::toggle_split_view,
            browser::is_split_view,
            browser::set_horizontal_tabs,
            browser::set_browser_layout
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
