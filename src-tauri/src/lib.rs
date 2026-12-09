pub mod conflicts;
pub mod db;
pub mod gacha;
pub mod gamebanana;
pub mod games;
pub mod install;
pub mod library;
pub mod models;
mod portraits;
pub mod rabbitfx;
pub mod profiles;
pub mod state;
mod steam;

use tauri::{Emitter, Manager};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            // A second launch (e.g. from a pullr:// link) lands here. With the "deep-link"
            // feature the plugin also forwards the link to `on_open_url` below, so handling
            // argv here too would queue the same install twice.
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_shell::init())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            let state = state::AppState::new(data_dir)?;
            app.manage(state);

            #[cfg(desktop)]
            {
                use tauri_plugin_deep_link::DeepLinkExt;
                let _ = app.deep_link().register_all();
                let handle = app.handle().clone();
                app.deep_link().on_open_url(move |event| {
                    for url in event.urls() {
                        install::handle_deep_link(&handle, url.as_str());
                    }
                });
            }
            // First-launch argv (Windows passes the link as an argument).
            for arg in std::env::args().skip(1) {
                if arg.starts_with("pullr:") {
                    let h = app.handle().clone();
                    let a = arg.clone();
                    tauri::async_runtime::spawn(async move {
                        tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
                        install::handle_deep_link(&h, &a);
                    });
                }
            }
            games::allow_mod_previews(app.handle());
            library::start_watcher(app.handle().clone());
            let _ = app.emit("app-ready", ());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            // games.rs
            games::list_games,
            games::game_status,
            games::get_settings,
            games::save_settings,
            games::set_mods_dir,
            games::launch_game,
            games::detect_launch,
            games::set_steam_xxmi_option,
            games::setup_steam_and_launch,
            // library.rs
            library::list_mods,
            library::set_mod_enabled,
            library::delete_mod,
            library::set_mod_character,
            library::open_mod_folder,
            library::import_scan,
            library::link_mod,
            library::install_local_archive,
            library::auto_link,
            // portraits.rs
            portraits::character_portraits,
            // profiles.rs
            profiles::list_profiles,
            profiles::create_profile,
            profiles::switch_profile,
            profiles::rename_profile,
            profiles::delete_profile,
            // gamebanana.rs
            gamebanana::gb_list_mods,
            gamebanana::gb_characters,
            gamebanana::gb_mod_detail,
            gamebanana::gb_member,
            // install.rs
            install::install_mod,
            install::install_from_url,
            install::list_downloads,
            install::clear_downloads,
            install::check_updates,
            install::update_mod,
            install::take_deep_link,
            // conflicts.rs
            conflicts::scan_conflicts,
            conflicts::ignore_conflict,
            conflicts::conflict_key_sites,
            conflicts::rebind_key,
            conflicts::set_key_enabled,
            rabbitfx::rabbitfx_status,
            rabbitfx::rabbitfx_fix,
            // gacha/
            gacha::gacha_accounts,
            gacha::gacha_set_active,
            gacha::gacha_rename_account,
            gacha::gacha_create_account,
            gacha::gacha_delete_account,
            gacha::gacha_get_game_dir,
            gacha::gacha_set_game_dir,
            gacha::gacha_discover,
            gacha::gacha_sync,
            gacha::gacha_stats,
            gacha::gacha_banner_records,
            gacha::gacha_import,
            gacha::gacha_export,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
