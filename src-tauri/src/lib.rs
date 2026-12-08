#![allow(clippy::too_many_arguments)]

mod account;
mod backend;
mod calendar;
mod commands;
mod contact;
mod db;
mod error;
mod event;
mod filters;
mod keyring;
mod logging;
mod mail;
mod meet;
mod message;
mod oauth;
mod ops;
mod path_validation;
mod provider;
mod state;

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;

use state::AppState;
use tauri::Manager;

const EXIT_RUNNING: u8 = 0;
const EXIT_CLEANING: u8 = 1;
const EXIT_ALLOWED: u8 = 2;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    #[cfg(target_os = "android")]
    let builder = builder.plugin(tauri_plugin_fs::init());
    let app = builder
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_os::init())
        .setup(|app| {
            let data_dir = resolve_data_dir(app.handle())?;
            std::fs::create_dir_all(&data_dir)?;

            logging::init(&data_dir)?;
            log::info!("Starting Emails application");
            log::info!("Data directory: {}", data_dir.display());

            oauth::init_token_store(&data_dir)?;

            let app_state = AppState::new(data_dir)?;
            app.manage(app_state);
            let lifecycle_ids = {
                let state = app.state::<AppState>();
                commands::meet::pending_lifecycle_ids(&state)
            };
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                let state = handle.state::<AppState>();
                commands::meet::sweep_pending(&state, lifecycle_ids).await;
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app::quit_app,
            commands::app::get_last_view,
            commands::app::save_last_view,
            commands::accounts::list_accounts,
            commands::accounts::add_account,
            commands::accounts::get_account_config,
            commands::accounts::update_account,
            commands::accounts::delete_account,
            commands::accounts::abandon_zoom_account,
            commands::accounts::discover_mail_servers,
            commands::mail::list_folders,
            commands::mail::get_messages,
            commands::mail::search_messages_server,
            commands::mail::import_search_hit,
            commands::mail::get_message_body,
            commands::mail::get_message_html_with_images,
            commands::mail::get_threaded_messages,
            commands::mail::get_thread_messages,
            commands::mail::unthread_message,
            commands::mail::create_folder,
            commands::mail::delete_folder,
            commands::mail::save_attachment,
            commands::attachment_files::open_attachment,
            commands::mail::save_message_as_eml,
            commands::sync_cmd::trigger_sync,
            commands::sync_cmd::sync_folder,
            commands::sync_cmd::prefetch_bodies,
            commands::compose::send_message,
            commands::compose::save_draft,
            commands::compose::pgp_check_recipients,
            commands::outbox::list_outbox,
            commands::outbox::retry_outbox_op,
            commands::outbox::discard_outbox_op,
            commands::attachments::pick_attachments,
            commands::attachments::release_attachment,
            commands::contacts::list_contact_books,
            commands::contacts::list_contacts,
            commands::contacts::get_contact,
            commands::contacts::create_contact,
            commands::contacts::update_contact,
            commands::contacts::delete_contact,
            commands::contacts::search_contacts,
            commands::contacts::search_contacts_for_account,
            commands::contacts::search_collected_contacts,
            commands::contacts::get_default_contact_book,
            commands::contacts::set_default_contact_book,
            commands::contacts::sync_contacts,
            commands::meet::meet_talk_login_start,
            commands::meet::meet_talk_login_complete,
            commands::meet::meet_matrix_login_start,
            commands::meet::meet_matrix_login_complete,
            commands::meet::meet_zoom_login_start,
            commands::meet::meet_zoom_login_complete,
            commands::meet::visio::meet_visio_login_start,
            commands::meet::visio::meet_visio_login_complete,
            commands::meet::visio::meet_visio_login_cancel,
            commands::meet::meet_create_url,
            commands::meet::meet_discard_pending,
            commands::sync_cmd::start_idle,
            commands::sync_cmd::stop_idle,
            commands::oauth::oauth_start,
            commands::oauth::oauth_complete,
            commands::oauth::oauth_has_tokens,
            commands::oauth::oauth_get_ms_profile,
            commands::oauth::jmap_oidc_start,
            commands::oauth::jmap_oidc_complete,
            commands::oauth::open_oauth_url,
            commands::links::clean_url,
            commands::links::open_link,
            commands::actions::move_messages,
            commands::actions::move_messages_cross_account,
            commands::actions::delete_messages,
            commands::actions::set_message_flags,
            commands::actions::copy_messages,
            commands::actions::mark_account_read,
            commands::filters::list_filters,
            commands::filters::save_filter,
            commands::filters::delete_filter,
            commands::filters::apply_filters_to_folder,
            commands::calendar::list_calendars,
            commands::calendar::list_archived_graph_calendars,
            commands::calendar::acknowledge_archived_graph_calendar,
            commands::calendar::create_calendar,
            commands::calendar::update_calendar,
            commands::calendar::delete_calendar,
            commands::calendar::get_events,
            commands::calendar_actions::list_calendar_occurrences,
            commands::calendar_actions::repair_calendar_occurrence,
            commands::calendar_actions::read_calendar_event_set,
            commands::calendar_actions::plan_calendar_action,
            commands::calendar_actions::plan_calendar_occurrence_action,
            commands::calendar_actions::execute_calendar_action,
            commands::calendar_actions::get_calendar_action,
            commands::calendar_actions::list_pending_calendar_actions,
            commands::calendar_actions::discard_calendar_action,
            commands::calendar_actions::create_calendar_event,
            commands::calendar::get_calendar_event,
            commands::calendar::get_event_recurrence_objects,
            commands::calendar::plan_event_recurrence_mutation,
            commands::calendar::update_event_recurrence_occurrence,
            commands::calendar::list_invites,
            commands::calendar::mark_invite_managed,
            commands::calendar::list_room_suggestions,
            commands::calendar::check_room_availability,
            commands::calendar::get_participant_schedules,
            commands::calendar::create_event,
            commands::calendar::update_event,
            commands::calendar::delete_event,
            commands::calendar::move_event_to_calendar,
            commands::calendar::list_calendar_import_targets,
            commands::calendar::get_default_import_calendar,
            commands::calendar::set_default_import_calendar,
            commands::calendar::preview_calendar_attachment,
            commands::calendar::import_calendar_attachment,
            commands::calendar::get_email_invites,
            commands::calendar::get_invite_status,
            commands::calendar::respond_to_invite,
            commands::calendar::respond_to_event,
            commands::calendar::send_invites,
            commands::calendar::notify_calendar_event,
            commands::calendar::process_invite_reply,
            commands::calendar::process_cancelled_invite,
            commands::calendar::unsubscribe_calendar,
            commands::calendar::sync_calendars,
            commands::calendar::list_timezones,
            commands::calendar::get_default_timezone,
            commands::pgp::pgp_list_keys,
            commands::pgp::pgp_get_key,
            commands::pgp::pgp_import_key,
            commands::pgp::pgp_pick_and_import_key,
            commands::pgp::pgp_delete_key,
            commands::pgp::pgp_export_public,
            commands::pgp::pgp_wkd_fetch,
            commands::pgp::pgp_list_cards,
            commands::pgp::pgp_card_details,
            commands::pgp::pgp_auto_link_cards,
            commands::pgp::pgp_provide_secret,
            commands::pgp::pgp_cancel_secret,
            commands::pgp::pgp_forget_all,
            commands::pgp::pgp_forget_card,
            commands::pgp::pgp_decrypt_message,
            commands::pgp::pgp_verify_message,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    let exit_phase = Arc::new(AtomicU8::new(EXIT_RUNNING));
    app.run(move |app, event| {
        let tauri::RunEvent::ExitRequested { code, api, .. } = event else {
            return;
        };

        match exit_phase.compare_exchange(
            EXIT_RUNNING,
            EXIT_CLEANING,
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(_) => {
                api.prevent_exit();
                let app = app.clone();
                let exit_phase = Arc::clone(&exit_phase);
                tauri::async_runtime::spawn(async move {
                    log::info!("Stopping account workers before application exit");
                    {
                        let state = app.state::<AppState>();
                        state.stop_all_op_workers().await;
                    }
                    exit_phase.store(EXIT_ALLOWED, Ordering::Release);
                    app.exit(code.unwrap_or(0));
                });
            }
            Err(EXIT_CLEANING) => {
                log::warn!("Second exit request received; forcing application exit");
            }
            Err(EXIT_ALLOWED) => {}
            Err(_) => unreachable!("invalid application exit phase"),
        }
    });
}

fn resolve_data_dir(
    app: &tauri::AppHandle,
) -> std::result::Result<std::path::PathBuf, Box<dyn std::error::Error>> {
    // Desktop: keep the previous `~/.local/share/chithi` layout.
    // Mobile: use the sandboxed app-data dir from Tauri's path resolver — only
    // that location is writable inside the app sandbox on Android/iOS.
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        return Ok(app.path().app_data_dir()?);
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let _ = app;
        let base = dirs::data_local_dir().unwrap_or_else(|| {
            let home = std::env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
            std::path::PathBuf::from(home).join(".local").join("share")
        });
        Ok(base.join("chithi"))
    }
}
