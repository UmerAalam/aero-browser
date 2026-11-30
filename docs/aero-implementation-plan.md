# Aero Browser implementation plan

## Validated native-WebView approach

Tauri 2 models a native `Window` separately from its `Webview`. Its upstream
`examples/multiwebview` creates a bare `Window` with `WindowBuilder` and attaches
multiple native webviews using `Window::add_child(WebviewBuilder, position, size)`.
The API is currently gated behind Tauri's `unstable` feature and is documented
as a desktop API. Aero therefore uses this native API for the Windows MVP and
keeps the native tab host behind a Rust boundary so a future stable Tauri API or
platform-specific host can replace it.

References:

- [Tauri multiwebview example](https://github.com/tauri-apps/tauri/blob/dev/examples/multiwebview/main.rs)
- [Tauri `Window::add_child` implementation](https://github.com/tauri-apps/tauri/blob/dev/crates/tauri/src/window/mod.rs)
- [Tauri feature declarations](https://github.com/tauri-apps/tauri/blob/dev/crates/tauri/Cargo.toml)

Each tab is its own native WebView child, not an iframe or a bundled browser
engine. WebView2 is supplied by Windows. The Rust API's unstable status and
platform-specific WebView behavior are risks; macOS and Linux support must be
validated independently and is not claimed by the Windows MVP.

## MVP architecture and sequence

1. Create a bare native window and attach a trusted local chrome WebView plus
   independent native page WebViews. Keep geometry, visibility, navigation,
   tab lifetime, and native errors in a Rust host adapter.
2. Keep the React/TypeScript chrome separate from page content. Expose a narrow
   command surface; only the trusted chrome webview gets capabilities, and each
   command checks its caller. External pages receive no privileged IPC.
3. Implement browser controls (address/search, back, forward, reload, new/close
   tab, active tab) and report page navigation/title changes to the chrome.
4. Put history and bookmarks behind a Rust storage interface and typed command
   DTOs. Use SQLite from Rust and protect sensitive stored records with a key
   from the operating system's credential store. Keep schema/migrations and
   storage provider details behind that interface.
5. Add focused Rust tests for address normalization and storage encoding, then
   validate the desktop frontend and Windows Tauri build where the environment
   supports the required Node, Rust, and WebView2 toolchains.

## Storage evolution

The MVP does not let the WebView open SQLite directly. Rust owns the connection
and exposes domain operations, keeping the UI independent from a database
driver. A versioned SQL schema and migration boundary make a later Drizzle/SQL
adapter or alternate provider possible without changing the browser UI or
command DTOs. Drizzle is intentionally not a second live writer in this MVP:
that would bypass the Rust storage boundary and complicate OS-key-backed
encryption. There is no sync endpoint or end-to-end encryption in scope.
