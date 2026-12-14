# Changelog

All notable changes to **LLM Watch** (formerly **LLM Meter**) are documented in this file.

## [v0.3.0-beta.1] - 2026-12-14

### Added
- **Persistent Overlay Window Position**: remembers the exact `(x, y)` position where you last placed the overlay window (saved under `[window]` in `~/.config/llm-watch/config.toml`), restores it across hide/reopen and restarts, defaults first-ever launch to top-right below the panel bar, and clamps safely onto active monitors if displays change.

### Fixed
- **Top-Bar Percentage Disappearing on GNOME Shell**: hooks `StatusNotifierWatcher` reconnects (`watcher_online`) and periodically nudges `XAyatanaLabel` with a zero-width space (`\u{200B}`) so `ubuntu-appindicators` re-attaches the top-bar percentage label whenever GNOME Shell/Clutter relayouts detach it.

## [v0.2.0-beta.5] - 2026-12-10

### Added
- **Provider-Synced Top-Bar Badge & Interactive Menu**: switching tabs in the overlay (or selecting **Overview (Tightest)** / a provider directly from the top-bar AppIndicator menu) updates the top-bar logo and percentage to match; `Overview` tracks the tightest quota across enabled providers.
- **Per-Provider Top Bar Metric Selector**: added a **TOP BAR METRIC** selector (`Auto` or any available rate window such as `5-hour`, `weekly`, `MCP`) in each provider detail view, persisted under `providers.selected` and `providers.tray_window` in `~/.config/llm-watch/config.toml`.
- **Movable Wayland/X11 Overlay**: added a top drag grip (`gtk::WindowHandle`) and guarded `connect_is_active_notify` against Mutter move/resize grabs so dragging does not dismiss the overlay.
- **Wrapped 3–4 Column Tab Grid & Responsive Height**: replaced horizontal tab scrolling with a wrapping `gtk::FlowBox` (3–4 columns per row) and content-adaptive `ScrolledWindow` sizing capped proportionally to monitor height.

## [v0.2.0-beta.4] - 2026-12-09

### Added
- **Zero-Friction `codexbar` CLI Auto-Install** (`install.sh`): automatically downloads and SHA-256 verifies `CodexBarCLI` (`v0.85.0`) into `~/.local/lib/codexbar-cli` + `~/.local/bin/codexbar` whenever `codexbar` is not already installed (`SKIP_CODEXBAR=1` opts out).
- **Unified Installer for Tarballs & Source Builds**: bundled `install.sh` directly inside the Linux x86_64 release tarball so both binary and source installs are a single `./install.sh` step without requiring Rust/Cargo for tarball users.

## [v0.2.0-beta.3] - 2026-12-09

### Fixed
- **GNOME App Grid `PATH` Resolution** (`src/cli.rs`): automatically fall back to `~/.local/bin/codexbar`, `~/.local/lib/codexbar-cli/codexbar`, `/home/linuxbrew/.linuxbrew/bin/codexbar`, and `/usr/local/bin/codexbar` when `codexbar` is not on the desktop launcher `PATH`, and augment child `PATH` so `codexbar` can also find `~/.local/bin/agy`, `claude`, and `gemini`.

## [v0.2.0-beta.2] - 2026-12-09

### Changed
- **Rebranded to LLM Watch**: renamed package, binary (`llm-watch`), desktop entry (`llm-watch.desktop`), tray ID, and GTK application ID (`io.github.tamzidpeace.LLMWatch`), plus repository `tamzidpeace/llm-watch`.
- **Config & Secrets Migration**: moved config/secrets/cache paths to `~/.config/llm-watch/` and `~/.cache/llm-watch/` with automatic seamless fallback/migration from legacy `~/.config/llm-meter/`.

### Added
- **App Logo & GNOME Integration**: new obsidian/indigo squircle SVG app logo (`data/llm-watch.svg`), `StartupWMClass`, `window.set_icon_name`, and `gtk-update-icon-cache` refresh in `install.sh` and docs.
- **Documentation Screenshots & Credits**: bundled clean `--fake-data` screenshots in `docs/screenshots/` and added CodexBar acknowledgements to `README.md`.

### Fixed
- **GTK4 CLI Flag Handling**: switched to `app.run_with_args(&[])` so `--tray`, `--fake-data`, and `--capture-screenshots` pass through cleanly without `GApplication` rejecting unknown flags.

## [v0.2.0-beta.1] - 2026-12-09

### Added
- **Borderless CodexBar-style Overlay UI** (`356×660`): undecorated dark shell with top icon-above-label tab strip (`Overview` + enabled providers with colored accent underlines), crossfade stack, compact menu footer (`Refresh`, `Settings…`, `Quit`), `Esc` / outside-focus auto-dismiss, and `--tray` silent startup flag.
- **Cairo Vector Logos** (`src/icons.rs`): crisp vector logos for all 9 curated providers (`antigravity`, `zai`, `claude`, `gemini`, `codex`, `cursor`, `copilot`, `openrouter`, `deepseek`) plus `overview` and `settings`.
- **Readable Top-Bar `[Logo] 85%` Indicator**: enabled `ksni` `ayatana` feature (`XAyatanaLabel` + `XAyatanaLabelGuide`) paired with a `64×64` centered white provider logo and bottom-right status dot; middle-click, double-click, and menu `"Open / Hide Overlay"` toggle visibility.
- **Native Rust `z.ai / GLM` Client** (`src/zai.rs`): direct HTTPS client against `api.z.ai` monitor endpoints for 5-hour + MCP quotas, `QUOTA DETAILS` (`Token quota`, `MCP quota`, `search-prime`, `web-reader`, `zread`), 24h **Hourly Tokens** chart, and 30d daily chart — eliminating upstream CLI segfaults.
- **Curated Provider Registry & Live Toggles** (`src/providers.rs`): 4 core providers (`antigravity`, `zai`, `claude`, `gemini`) enabled by default plus 5 popular providers (`codex`, `cursor`, `copilot`, `openrouter`, `deepseek`) toggleable live in Settings without restart.
- **Token & AI Cost Radar** (`src/pricing.rs`, `src/models.rs`, `src/chart.rs`): Overview 30-day spend & token summary card, `Today` / `30d` / `30d tokens` / `Requests` grid, public API USD fallback estimator, rolling `Recent windows`, `Projects · 30d`, interactive hover charts (`64px` compact height), and custom `6px` quota bars with vertical pace-marker ticks.
- **Documentation**: `docs/INSTALL.md`, `docs/PROVIDERS.md`, `docs/CONFIGURATION.md`, `docs/TROUBLESHOOTING.md`, and updated `README.md`.

### Fixed
- **z.ai Overview Accuracy**: `ProviderSnapshot::headline_windows` excludes auxiliary `MCP` windows when a primary token quota exists, so Overview and the top-bar badge reflect `5-hour` token quota instead of `MCP 0% left`.
- **Antigravity Duplicate Quota Rows**: deduplicates `primary`/`secondary` windows against `extra_rate_windows`.
- **Concurrent Pollers**: `usage` and `cost` poll concurrently via `tokio::join!` so slow/unauthenticated usage probes do not block local cost & project rendering.
- **GTK Startup Cleanliness**: escaped `&` in Settings group description (`Pango` warning) and updated default `config.toml` seeding.

## [v0.1.0] - 2026-12-09

### Added
- Initial GTK4/libadwaita prototype wrapping `codexbar` CLI JSON output with basic `TabView` window, 30-day chart, Settings tab, and `ksni` tray icon.
