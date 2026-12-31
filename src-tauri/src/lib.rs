mod core;
mod sync;
mod update;
use crate::core::{Role, Session, SyncConfig, R};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::{Manager, State};
use tokio::sync::Mutex;
struct AppState {
    path: PathBuf,
    session: Mutex<Option<Session>>,
    syncing: AtomicBool,
    update: Mutex<Option<update::Pending>>,
}
#[derive(Serialize)]
struct User {
    id: u32,
    username: String,
    name: String,
}
fn user(s: &Session) -> User {
    let owner = s.vault.role == Role::Owner;
    User {
        id: if owner { 1 } else { 2 },
        username: if owner { "owner" } else { "partner" }.into(),
        name: s.vault.name.clone(),
    }
}
fn sref<'a>(s: &'a Option<Session>) -> R<&'a Session> {
    s.as_ref().ok_or("Хранилище закрыто".into())
}
fn smut<'a>(s: &'a mut Option<Session>) -> R<&'a mut Session> {
    s.as_mut().ok_or("Хранилище закрыто".into())
}
fn store(s: &mut Session, path: &std::path::Path, next: core::Vault) -> R<()> {
    let old = std::mem::replace(&mut s.vault, next);
    if let Err(e) = s.persist(path) {
        s.vault = old;
        return Err(e);
    }
    Ok(())
}
#[tauri::command]
async fn profile_status(st: State<'_, AppState>) -> R<Value> {
    let s = st.session.lock().await;
    Ok(json!({"exists":core::exists(&st.path)?,"user":s.as_ref().map(user)}))
}
#[tauri::command]
async fn setup_profile(
    st: State<'_, AppState>,
    name: String,
    role: Role,
    password: String,
) -> R<Value> {
    let mut s = st.session.lock().await;
    let (session, recovery) = core::setup(&st.path, name, role, &password)?;
    let u = user(&session);
    *s = Some(session);
    Ok(json!({"user":u,"recovery":recovery}))
}
#[tauri::command]
async fn unlock_profile(st: State<'_, AppState>, password: String) -> R<User> {
    let mut s = st.session.lock().await;
    if s.is_some() {
        return Err("Сначала закройте текущее хранилище".into());
    }
    let session = core::unlock(&st.path, &password)?;
    let u = user(&session);
    *s = Some(session);
    Ok(u)
}
#[tauri::command]
async fn recover_profile(st: State<'_, AppState>, recovery: String, password: String) -> R<User> {
    let mut s = st.session.lock().await;
    if s.is_some() {
        return Err("Сначала закройте текущее хранилище".into());
    }
    let session = core::recover(&st.path, &recovery, &password)?;
    let u = user(&session);
    *s = Some(session);
    Ok(u)
}
#[tauri::command]
async fn lock_profile(st: State<'_, AppState>) -> R<()> {
    let mut s = st.session.lock().await;
    *s = None;
    Ok(())
}
#[tauri::command]
async fn change_password(st: State<'_, AppState>, old: String, new: String) -> R<()> {
    let s = st.session.lock().await;
    sref(&s)?;
    core::change_password(&st.path, &old, &new)
}
#[tauri::command]
async fn read_plan(st: State<'_, AppState>, month: String) -> R<Value> {
    let s = st.session.lock().await;
    core::get(&sref(&s)?.vault, &month)
}
#[tauri::command]
async fn write_plan(st: State<'_, AppState>, month: String, base: Value, next: Value) -> R<Value> {
    let mut s = st.session.lock().await;
    let s = smut(&mut s)?;
    let mut v = s.vault.clone();
    let n = core::save(&mut v, &month, &base, &next)?;
    let amount = core::reduce(&v.ops).conflicts.len();
    store(s, &st.path, v)?;
    Ok(json!({"changes":n,"conflicts":amount,"state":core::get(&s.vault,&month)?}))
}
#[tauri::command]
async fn read_stats(st: State<'_, AppState>) -> R<Vec<Value>> {
    let s = st.session.lock().await;
    Ok(core::stats(&sref(&s)?.vault))
}
#[tauri::command]
async fn get_conflicts(st: State<'_, AppState>) -> R<Vec<core::Conflict>> {
    let s = st.session.lock().await;
    Ok(core::reduce(&sref(&s)?.vault.ops)
        .conflicts
        .into_values()
        .collect())
}
#[tauri::command]
async fn resolve_conflict(st: State<'_, AppState>, id: String, incoming: bool) -> R<()> {
    let mut s = st.session.lock().await;
    let s = smut(&mut s)?;
    let mut v = s.vault.clone();
    core::resolve(&mut v, &id, incoming)?;
    store(s, &st.path, v)
}
#[tauri::command]
async fn import_legacy(st: State<'_, AppState>, bytes: Vec<u8>) -> R<Value> {
    let records = core::read_legacy(&bytes)?;
    let mut s = st.session.lock().await;
    let s = smut(&mut s)?;
    let mut v = s.vault.clone();
    let result = core::migrate(&mut v, records)?;
    store(s, &st.path, v)?;
    Ok(result)
}
#[tauri::command]
async fn backup_vault(st: State<'_, AppState>) -> R<String> {
    let s = st.session.lock().await;
    sref(&s)?;
    core::export_encrypted(&st.path)
}
#[tauri::command]
async fn restore_vault(st: State<'_, AppState>, backup: String, password: String) -> R<User> {
    let mut s = st.session.lock().await;
    if backup.len() > 40 * 1024 * 1024 {
        return Err("Слишком большая копия".into());
    }
    if s.is_some() {
        return Err("Хранилище уже открыто".into());
    }
    let session = core::restore_encrypted(&st.path, &backup, &password)?;
    let u = user(&session);
    *s = Some(session);
    Ok(u)
}
#[tauri::command]
async fn generate_key(st: State<'_, AppState>) -> R<String> {
    let s = st.session.lock().await;
    sref(&s)?;
    Ok(core::key_text())
}
#[tauri::command]
async fn sync_settings(st: State<'_, AppState>) -> R<Value> {
    let s = st.session.lock().await;
    let v = &sref(&s)?.vault;
    let c=v.config.as_ref().map(|c|json!({"base":c.base,"username":c.username,"shared":c.shared,"plan":c.plan,"private":c.private,"automatic":c.automatic,"configured":true}));
    Ok(
        json!({"config":c,"role":v.role,"pending":v.ops.iter().filter(|o|!v.remote_ids.contains(&o.id)).count(),"conflicts":core::reduce(&v.ops).conflicts.len(),"lastSync":v.last_sync,"busy":st.syncing.load(Ordering::Acquire)}),
    )
}
#[tauri::command]
async fn configure_sync(st: State<'_, AppState>, mut config: SyncConfig) -> R<()> {
    let mut s = st.session.lock().await;
    let s = smut(&mut s)?;
    if st.syncing.load(Ordering::Acquire) {
        return Err("Дождитесь синхронизации".into());
    }
    let mut v = s.vault.clone();
    if let Some(old) = &v.config {
        if config.password.is_empty() {
            config.password = old.password.clone()
        }
        if config.family_key.is_empty() {
            config.family_key = old.family_key.clone()
        }
        if config.private_key.is_empty() {
            config.private_key = old.private_key.clone()
        }
        if !v.remote_ids.is_empty()
            && (config.base.trim_end_matches('/') != old.base.trim_end_matches('/')
                || config.username != old.username
                || config.shared != old.shared
                || config.plan != old.plan
                || config.private != old.private
                || config.family_key != old.family_key
                || config.private_key != old.private_key)
        {
            return Err("Хранилище уже связано с облаком. Для смены пространства нужна новая локальная копия с импортом".into());
        }
    }
    sync::validate(&config)?;
    v.config = Some(config);
    store(s, &st.path, v)
}
struct SyncFlag<'a>(&'a AtomicBool);
impl Drop for SyncFlag<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release)
    }
}
#[tauri::command]
async fn run_sync(st: State<'_, AppState>) -> R<sync::Report> {
    if st.syncing.swap(true, Ordering::AcqRel) {
        return Err("Синхронизация уже выполняется".into());
    }
    let _guard = SyncFlag(&st.syncing);
    let (config, role, ops, known, etags, actor) = {
        let s = st.session.lock().await;
        let v = &sref(&s)?.vault;
        (
            v.config.clone().ok_or("Nextcloud ещё не настроен")?,
            v.role.clone(),
            v.ops.clone(),
            v.remote_ids.clone(),
            v.remote_etags.clone(),
            v.actor.clone(),
        )
    };
    let result = sync::sync(&config, &role, &ops, &known, &etags).await?;
    let mut s = st.session.lock().await;
    let s = smut(&mut s)?;
    if s.vault.actor != actor || s.vault.config.as_ref() != Some(&config) {
        return Err("Хранилище или настройки изменились".into());
    }
    let mut v = s.vault.clone();
    let got = core::merge(&mut v, result.incoming)?;
    v.remote_ids.extend(result.remote_ids);
    v.remote_etags.extend(result.remote_etags);
    v.last_sync = Some(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
    );
    let report = sync::Report {
        uploaded: result.uploaded,
        received: got,
        conflicts: core::reduce(&v.ops).conflicts.len(),
        pending: v
            .ops
            .iter()
            .filter(|o| !v.remote_ids.contains(&o.id))
            .count(),
    };
    store(s, &st.path, v)?;
    Ok(report)
}
#[tauri::command]
async fn check_update(st: State<'_, AppState>) -> R<Option<update::Visible>> {
    let p = update::check().await?;
    let mut m = st.update.lock().await;
    let visible = p.as_ref().map(update::Pending::visible);
    *m = p;
    Ok(visible)
}
#[tauri::command]
async fn install_update(app: tauri::AppHandle, st: State<'_, AppState>, token: String) -> R<()> {
    let p = st
        .update
        .lock()
        .await
        .take()
        .ok_or("Обновление устарело; перезапустите программу")?;
    if p.token != token {
        return Err("Обновление не подтверждено")?;
    }
    let path = update::download(&app, &p).await?;
    let s = st.session.lock().await;
    if let Some(s) = s.as_ref() {
        s.persist(&st.path)?
    }
    update::install(&app, &path, &p)?;
    Ok(())
}
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init());
    #[cfg(target_os = "android")]
    let builder = builder.plugin(update::installer_plugin());
    builder
        .setup(|app| {
            let mut data = app.path().app_data_dir()?;
            #[cfg(target_os = "windows")]
            if let Ok(profile) = std::env::var("FINANSES_PROFILE") {
                if !profile.is_empty()
                    && profile.len() <= 40
                    && profile
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
                {
                    data = data.join("profiles").join(profile);
                }
            }
            std::fs::create_dir_all(&data)?;
            app.manage(AppState {
                path: data.join("vault.sqlite3"),
                session: Mutex::new(None),
                syncing: AtomicBool::new(false),
                update: Mutex::new(None),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            profile_status,
            setup_profile,
            unlock_profile,
            recover_profile,
            lock_profile,
            change_password,
            read_plan,
            write_plan,
            read_stats,
            get_conflicts,
            resolve_conflict,
            import_legacy,
            backup_vault,
            restore_vault,
            generate_key,
            sync_settings,
            configure_sync,
            run_sync,
            check_update,
            install_update
        ])
        .run(tauri::generate_context!())
        .expect("Finanses failed to start");
}
