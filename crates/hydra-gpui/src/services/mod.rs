//! Background work: each module drives a hydra-* crate and reports to the
//! UI through `ui_thread`.

pub mod achievement_export;
pub mod achievement_setup;
pub mod achievements;
// Dev-OS fork
pub mod ally_power; // Dev-OS fork
pub mod analytics;
pub mod app_update;
pub mod app_updated;
pub mod auth;
#[cfg(target_os = "linux")]
pub mod auth_gtk;
pub mod auth_window;
pub mod autolaunch;
pub mod battery; // Dev-OS fork
pub mod bilan; // Dev-OS fork
pub mod break_reminder;
pub mod chat;
pub mod checkout;
pub mod classics;
pub mod classics_scan;
pub mod cloud_saves;
pub mod collection_modals;
pub mod collections;
pub mod common_redist;
pub mod covered;
pub mod custom_games;
pub mod decky;
pub mod deeplink;
pub mod deleting;
pub mod device_profile; // Dev-OS fork
pub mod disk_cleanup; // Dev-OS fork
pub mod download_hours; // Dev-OS fork
pub mod download_indicator;
pub mod download_sources;
pub mod downloads;
pub mod electron_cleanup;
pub mod elsewhere; // Dev-OS fork
pub mod epic;
pub mod epic_artwork_queue;
pub mod epic_auth_window;
pub mod epic_launch;
pub mod epic_linux;
pub mod epic_managed;
pub(crate) mod epic_prefix;
pub mod error_screen;
pub mod favorites;
pub mod features;
pub mod feedback;
pub mod file_dialog;
pub mod file_icon;
pub mod find; // Dev-OS fork
pub mod game_assets;
pub mod game_menu;
pub mod game_notes;
pub mod game_pause; // Dev-OS fork // Dev-OS fork
pub mod game_shortcuts;
pub mod game_transfer;
pub mod games;
pub mod gamification;
pub mod gog; // Dev-OS fork
pub mod gog_auth_window; // Dev-OS fork
pub mod help;
#[cfg_attr(target_os = "linux", path = "hoster_browser/linux.rs")]
#[cfg(windows)]
pub mod home_app; // Dev-OS fork
pub mod hoster_browser;
pub mod hosters;
pub mod installed_version;
pub mod installer;
pub mod installer_signal; // Dev-OS fork
pub mod instance;
pub mod leaderboard_notifications;
pub mod leaderboards;
pub mod library_stores; // Dev-OS fork
pub mod library_sync;
pub mod main_window;
pub mod mem_stats;
pub mod missing_artwork;
pub mod network_cards; // Dev-OS fork
pub mod network_watch;
pub mod news; // Dev-OS fork
pub mod notification_store;
pub mod notifications;
pub mod notify;
pub mod offline_cache;
pub mod package_probe;
pub mod pc_copy; // Dev-OS fork
pub mod port_mods; // Dev-OS fork
pub mod port_updates;
pub mod power_save;
pub mod pr_builds;
pub mod prefs;
pub mod ps4_pkg;
pub mod screen_rate;
pub mod tonight; // Dev-OS fork // Dev-OS fork
pub mod voice; // Dev-OS fork
pub mod wishes; // Dev-OS fork // Dev-OS fork
// Dev-OS fork
pub mod advice;
pub mod captures;
pub mod clip_cut;
pub mod health;
pub mod many_games;
pub mod pad_battery; // Dev-OS fork
pub mod pad_support;
pub mod pc_stores; // Dev-OS fork
pub mod phone_alerts; // Dev-OS fork
pub mod play_status;
pub mod quit;
pub mod realtime;
pub mod redist_install; // Dev-OS fork
pub mod release_calendar; // Dev-OS fork
pub mod remote_control; // Dev-OS fork
pub mod remote_downloads; // Dev-OS fork
pub mod rendering;
pub mod run_as_admin;
pub mod save_stats;
mod save_stats_library;
pub mod server_away; // Dev-OS fork
pub mod shared_settings; // Dev-OS fork
pub mod social;
pub mod steam_browser;
pub mod steam_executable_check;
pub mod steam_install_watch;
pub mod steam_openid;
#[cfg(target_os = "linux")]
pub mod steam_page_helper;
#[cfg(windows)]
mod steam_page_thread;
pub mod steam_sessions;
pub mod steam_shortcuts;
pub mod steam_sync;
pub mod streaming; // Dev-OS fork
pub mod support;
pub mod taskbar_badge;
pub mod taskbar_identity;
pub mod to_finish;
pub mod torrent;
pub mod tray;
#[cfg(windows)]
pub mod tray_menu;
pub mod webview_host;
#[cfg(windows)]
pub mod webview_runtime;
