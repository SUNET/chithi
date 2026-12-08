use std::path::Path;
use std::time::{Duration, SystemTime};

use mail_parser::MimeHeaders;
use tauri::{AppHandle, Manager, State};

use super::mail::with_attachment;
use crate::error::{Error, Result};
use crate::state::AppState;

const STAGING_PREFIX: &str = "attachment-";
const STAGING_MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);

#[tauri::command]
pub async fn open_attachment(
    app: AppHandle,
    state: State<'_, AppState>,
    account_id: String,
    message_id: String,
    attachment_index: u32,
) -> Result<()> {
    let (filename, mime, contents) = read(&state, &account_id, &message_id, attachment_index)?;

    // Desktop shell openers can execute programs and shortcuts. Only pass known
    // document, media and archive extensions to them.
    #[cfg(any(target_os = "macos", target_os = "windows"))]
    if !desktop_document(&filename) {
        return Err(Error::Other(
            "Download this file to open it yourself.".into(),
        ));
    }

    let (directory, path) = stage(&app, &filename, &contents)?;
    open_with_system(&app, &path, &mime).await?;
    // A receiving app can read the file after the handoff returns.
    let _ = directory.keep();
    Ok(())
}

#[cfg(target_os = "ios")]
pub(super) async fn export(
    app: &AppHandle,
    state: &AppState,
    account_id: &str,
    message_id: &str,
    attachment_index: u32,
) -> Result<()> {
    let (filename, _, contents) = read(state, account_id, message_id, attachment_index)?;
    let (directory, path) = stage(app, &filename, &contents)?;
    present_ios_file(app, &path, true).await?;
    let _ = directory.keep();
    Ok(())
}

fn read(
    state: &AppState,
    account_id: &str,
    message_id: &str,
    attachment_index: u32,
) -> Result<(String, String, Vec<u8>)> {
    with_attachment(state, account_id, message_id, attachment_index, |part| {
        let mime = part
            .content_type()
            .and_then(|kind| Some(format!("{}/{}", kind.ctype(), kind.subtype()?)))
            .unwrap_or_else(|| "application/octet-stream".into());
        (
            attachment_filename(part.attachment_name(), &mime),
            mime,
            part.contents().to_vec(),
        )
    })
}

fn attachment_filename(name: Option<&str>, mime: &str) -> String {
    let leaf = name
        .and_then(|name| name.rsplit(['/', '\\']).next())
        .unwrap_or_default()
        .trim_matches([' ', '.']);
    let safe: String = leaf
        .chars()
        .map(|ch| {
            if ch.is_control() || "<>:\"|?*".contains(ch) {
                '_'
            } else {
                ch
            }
        })
        .collect();
    let mut filename = if safe.is_empty() {
        "attachment".into()
    } else {
        safe
    };
    if Path::new(&filename).extension().is_none() {
        let extension = match mime {
            "text/plain" => Some("txt"),
            "application/octet-stream" => None,
            _ => mime_guess::get_mime_extensions_str(mime).and_then(|exts| exts.first().copied()),
        };
        if let Some(extension) = extension {
            filename.push('.');
            filename.push_str(extension);
        }
    }
    // Windows reserves device names even when followed by an extension.
    #[cfg(target_os = "windows")]
    {
        let stem = filename
            .split('.')
            .next()
            .unwrap_or_default()
            .trim_end()
            .to_ascii_uppercase();
        let port = stem
            .strip_prefix("COM")
            .or_else(|| stem.strip_prefix("LPT"));
        if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || matches!(
                port,
                Some("1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³")
            )
        {
            filename.insert_str(0, "attachment-");
        }
    }
    filename
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn desktop_document(filename: &str) -> bool {
    let extension = Path::new(filename)
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    const DOCUMENT_EXTENSIONS: &str = "\
        7z aac avif bmp bz2 csv doc docm docx eml epub flac gif gz heic heif htm html ics \
        jfif jpeg jpg json key log m4a m4v markdown md mkv mov mp3 mp4 mpeg numbers odg odp \
        ods odt ogg opus pages pdf png ppt pptx rar rtf svg tar tif tiff txt vcf wav webm \
        webp xls xlsm xlsx xml xz zip";
    DOCUMENT_EXTENSIONS
        .split_ascii_whitespace()
        .any(|allowed| allowed == extension)
}

fn stage(
    app: &AppHandle,
    filename: &str,
    contents: &[u8],
) -> Result<(tempfile::TempDir, std::path::PathBuf)> {
    let root = app
        .path()
        .app_cache_dir()
        .map_err(|error| Error::Other(format!("Could not find the attachment cache: {error}")))?
        .join("opened-attachments");
    std::fs::create_dir_all(&root)?;
    let cutoff = SystemTime::now() - STAGING_MAX_AGE;
    for entry in std::fs::read_dir(&root)?.flatten() {
        if entry
            .file_name()
            .to_string_lossy()
            .starts_with(STAGING_PREFIX)
            && entry.file_type().is_ok_and(|kind| kind.is_dir())
            && entry
                .metadata()
                .and_then(|metadata| metadata.modified())
                .is_ok_and(|time| time < cutoff)
        {
            if let Err(error) = std::fs::remove_dir_all(entry.path()) {
                log::warn!("Could not remove a staged attachment: {error}");
            }
        }
    }

    let directory = tempfile::Builder::new()
        .prefix(STAGING_PREFIX)
        .tempdir_in(root)?;
    let path = directory.path().join(filename);
    std::fs::write(&path, contents)?;
    Ok((directory, path))
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
async fn open_with_system(_app: &AppHandle, path: &Path, _mime: &str) -> Result<()> {
    #[cfg(target_os = "linux")]
    use gio::prelude::FileExt;

    let path = path.to_owned();
    tokio::task::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        let result = gio::AppInfo::launch_default_for_uri(
            gio::File::for_path(path).uri().as_str(),
            gio::AppLaunchContext::NONE,
        )
        .map_err(|error| error.to_string());
        #[cfg(target_os = "macos")]
        let result = open::that(path).map_err(|error| error.to_string());
        result.map_err(Error::Other)
    })
    .await
    .map_err(|error| Error::Other(error.to_string()))?
}

#[cfg(target_os = "windows")]
async fn open_with_system(app: &AppHandle, path: &Path, _mime: &str) -> Result<()> {
    let path = path.to_owned();
    let (tx, rx) = tokio::sync::oneshot::channel();
    // ShellExecute can use COM handlers and needs the UI thread's STA.
    app.run_on_main_thread(move || {
        let _ = tx.send(open::that_detached(path));
    })
    .map_err(|error| Error::Other(error.to_string()))?;
    rx.await
        .map_err(|error| Error::Other(error.to_string()))??;
    Ok(())
}

#[cfg(target_os = "android")]
async fn open_with_system(app: &AppHandle, path: &Path, mime: &str) -> Result<()> {
    use jni::objects::JValue;

    let window = app
        .get_webview_window("main")
        .ok_or_else(|| Error::Other("No main window for opening the attachment".into()))?;
    let mime = mime_guess::from_path(path)
        .first_raw()
        .unwrap_or(mime)
        .to_owned();
    let path = path.to_string_lossy().into_owned();
    let (tx, rx) = tokio::sync::oneshot::channel();
    window
        .with_webview(move |webview| {
            webview.jni_handle().exec(move |env, activity, _| {
                let mut open = || -> jni::errors::Result<bool> {
                    let path = env.new_string(&path)?;
                    let mime = env.new_string(&mime)?;
                    env.call_method(
                        activity,
                        "openAttachment",
                        "(Ljava/lang/String;Ljava/lang/String;)Z",
                        &[JValue::Object(path.as_ref()), JValue::Object(mime.as_ref())],
                    )?
                    .z()
                };
                let result = open();
                if matches!(&result, Err(jni::errors::Error::JavaException)) {
                    let _ = env.exception_clear();
                }
                let _ = tx.send(result);
            });
        })
        .map_err(|error| Error::Other(error.to_string()))?;
    match rx.await {
        Ok(Ok(true)) => Ok(()),
        Ok(Ok(false)) => Err(Error::Other("No app could open this file.".into())),
        Ok(Err(error)) => Err(Error::Other(error.to_string())),
        Err(error) => Err(Error::Other(error.to_string())),
    }
}

#[cfg(target_os = "ios")]
async fn open_with_system(app: &AppHandle, path: &Path, _mime: &str) -> Result<()> {
    present_ios_file(app, path, false).await
}

#[cfg(target_os = "ios")]
async fn present_ios_file(app: &AppHandle, path: &Path, export: bool) -> Result<()> {
    extern "C" {
        fn chithi_present_attachment(
            controller: *mut std::ffi::c_void,
            path: *const std::ffi::c_char,
            export: bool,
        ) -> bool;
    }

    use std::os::unix::ffi::OsStrExt;
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| Error::Other("No main window for presenting the attachment".into()))?;
    let path = std::ffi::CString::new(path.as_os_str().as_bytes())
        .map_err(|error| Error::Other(error.to_string()))?;
    let (tx, rx) = tokio::sync::oneshot::channel();
    window
        .with_webview(move |webview| {
            // The controller is valid on this thread; the native function copies the path.
            let presented = unsafe {
                chithi_present_attachment(webview.view_controller(), path.as_ptr(), export)
            };
            let _ = tx.send(presented);
        })
        .map_err(|error| Error::Other(error.to_string()))?;
    if rx.await.map_err(|error| Error::Other(error.to_string()))? {
        Ok(())
    } else {
        let message = if export {
            "Could not present the system file picker."
        } else {
            "No app could open this file."
        };
        Err(Error::Other(message.into()))
    }
}
