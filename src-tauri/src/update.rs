use crate::core::R;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    io::Write,
    path::{Path, PathBuf},
    time::Duration,
};
use tauri::Manager;
const PRODUCT: &str = "com.familyfinance.local";
const CHANNEL: &str = "local-v1";
// Release engineering pins both values at compile time. In the private preview no endpoint is authorized.
const FEED: Option<&str> = Some(
    "https://github.com/KTL-deep/finanses/releases/latest/download/finanses-local-update.json",
);
const KEY: Option<&str> = Some(include_str!("update-public-key.txt"));
#[derive(Deserialize)]
struct Envelope {
    data: String,
    signature: String,
}
#[derive(Clone, Deserialize, Serialize)]
pub struct Artifact {
    os: String,
    arch: String,
    url: String,
    sha256: String,
    bytes: u64,
}
#[derive(Deserialize, Serialize)]
struct Manifest {
    product: String,
    channel: String,
    version: String,
    notes: String,
    artifacts: Vec<Artifact>,
}
#[derive(Clone)]
pub struct Pending {
    pub token: String,
    version: String,
    notes: String,
    artifact: Artifact,
}
#[derive(Serialize)]
pub struct Visible {
    token: String,
    version: String,
    notes: String,
}
impl Pending {
    pub fn visible(&self) -> Visible {
        Visible {
            token: self.token.clone(),
            version: self.version.clone(),
            notes: self.notes.clone(),
        }
    }
}
fn validate_url(s: &str) -> R<reqwest::Url> {
    let u = reqwest::Url::parse(s).map_err(|_| "Некорректный адрес обновления")?;
    if u.scheme() != "https"
        || u.host().is_none()
        || !u.username().is_empty()
        || u.password().is_some()
    {
        return Err("Обновления только по HTTPS".into());
    }
    Ok(u)
}
fn verified(raw: &[u8], key: &str, current: &str, os: &str, arch: &str) -> R<Option<Pending>> {
    let env: Envelope = serde_json::from_slice(raw).map_err(|_| "Неверный манифест")?;
    let data = STANDARD.decode(env.data).map_err(|_| "Неверный манифест")?;
    let keybytes: [u8; 32] = STANDARD
        .decode(key)
        .map_err(|_| "Ключ обновлений")?
        .try_into()
        .map_err(|_| "Ключ обновлений")?;
    let vk = VerifyingKey::from_bytes(&keybytes).map_err(|_| "Ключ обновлений")?;
    let sig = Signature::from_slice(
        &STANDARD
            .decode(env.signature)
            .map_err(|_| "Подпись обновления")?,
    )
    .map_err(|_| "Подпись обновления")?;
    vk.verify(&data, &sig)
        .map_err(|_| "Подпись обновления не соответствует доверенному ключу")?;
    let m: Manifest = serde_json::from_slice(&data).map_err(|_| "Неверный манифест")?;
    if m.product != PRODUCT || m.channel != CHANNEL {
        return Err("Пакет относится к другому приложению или каналу".into());
    }
    let v = semver::Version::parse(&m.version).map_err(|_| "Версия обновления")?;
    let cur = semver::Version::parse(current).map_err(|_| "Версия приложения")?;
    if v <= cur {
        return Ok(None);
    }
    let mut matches = m
        .artifacts
        .into_iter()
        .filter(|a| a.os == os && a.arch == arch);
    let a = matches.next().ok_or("Нет сборки для устройства")?;
    if matches.next().is_some()
        || a.bytes == 0
        || a.bytes > 500_000_000
        || a.sha256.len() != 64
        || !a.sha256.bytes().all(|c| c.is_ascii_hexdigit())
    {
        return Err("Некорректный файл обновления".into());
    }
    let u = validate_url(&a.url)?;
    let ext = if os == "android" { ".apk" } else { ".exe" };
    if !u.path().ends_with(ext) {
        return Err("Неподдерживаемый тип обновления".into());
    }
    Ok(Some(Pending {
        token: uuid::Uuid::new_v4().to_string(),
        version: m.version,
        notes: m.notes.chars().take(4000).collect(),
        artifact: a,
    }))
}
fn client() -> R<reqwest::Client> {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(180))
        .redirect(reqwest::redirect::Policy::custom(|a| {
            if a.previous().len() < 5 && a.url().scheme() == "https" {
                a.follow()
            } else {
                a.stop()
            }
        }))
        .build()
        .map_err(|_| "Не удалось создать клиент обновлений".into())
}
pub async fn check() -> R<Option<Pending>> {
    let (Some(feed), Some(key)) = (FEED, KEY) else {
        return Ok(None);
    };
    let mut r = client()?
        .get(validate_url(feed)?)
        .send()
        .await
        .map_err(|_| "Нет связи с источником обновлений")?;
    if !r.status().is_success() {
        return Err("Источник обновлений недоступен".into());
    }
    let mut b = Vec::new();
    while let Some(chunk) = r.chunk().await.map_err(|_| "Ошибка манифеста")? {
        if b.len() + chunk.len() > 128 * 1024 {
            return Err("Манифест слишком большой".into());
        }
        b.extend(chunk)
    }
    verified(
        &b,
        key,
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
    )
}
pub async fn download(app: &tauri::AppHandle, p: &Pending) -> R<PathBuf> {
    let dir = app
        .path()
        .app_cache_dir()
        .map_err(|_| "Ошибка каталога обновлений")?
        .join("updates");
    download_to(&dir, p).await
}
async fn download_to(dir: &Path, p: &Pending) -> R<PathBuf> {
    std::fs::create_dir_all(dir).map_err(|_| "Ошибка каталога обновлений")?;
    let ext = if p.artifact.os == "android" {
        "apk"
    } else {
        "exe"
    };
    let path = dir.join(format!("finanses-{}.{}", p.token, ext));
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|_| "Не удалось создать файл обновления")?;
    let result = async {
        let mut r = client()?
            .get(validate_url(&p.artifact.url)?)
            .send()
            .await
            .map_err(|_| "Не удалось скачать обновление")?;
        if !r.status().is_success() {
            return Err("Ошибка скачивания обновления".into());
        }
        let (mut n, mut hash) = (0u64, Sha256::new());
        while let Some(chunk) = r.chunk().await.map_err(|_| "Связь прервана")? {
            n += chunk.len() as u64;
            if n > p.artifact.bytes {
                return Err("Размер обновления не совпадает".into());
            }
            hash.update(&chunk);
            f.write_all(&chunk)
                .map_err(|_| "Не удалось записать обновление")?;
        }
        f.sync_all()
            .map_err(|_| "Не удалось сохранить обновление")?;
        if n != p.artifact.bytes
            || format!("{:x}", hash.finalize()) != p.artifact.sha256.to_lowercase()
        {
            return Err("Контрольная сумма обновления не совпадает".into());
        }
        Ok(())
    }
    .await;
    drop(f);
    if let Err(e) = result {
        let _ = std::fs::remove_file(&path);
        return Err(e);
    }
    Ok(path)
}
#[cfg(target_os = "windows")]
pub fn install(app: &tauri::AppHandle, path: &Path, _p: &Pending) -> R<()> {
    std::process::Command::new(path)
        .spawn()
        .map_err(|_| "Не удалось запустить установщик")?;
    app.exit(0);
    Ok(())
}
#[cfg(target_os = "android")]
#[derive(Clone)]
pub struct AndroidInstaller(pub tauri::plugin::PluginHandle<tauri::Wry>);
#[cfg(target_os = "android")]
pub fn installer_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri::plugin::Builder::new("finance-installer")
        .setup(|app, api| {
            let plugin =
                api.register_android_plugin("com.familyfinance.local", "FinanceInstaller")?;
            app.manage(AndroidInstaller(plugin));
            Ok(())
        })
        .build()
}
#[cfg(target_os = "android")]
pub fn install(app: &tauri::AppHandle, path: &Path, _p: &Pending) -> R<()> {
    let h = app.state::<AndroidInstaller>();
    let _:serde_json::Value=h.0.run_mobile_plugin("install",serde_json::json!({"path":path.to_string_lossy()})).map_err(|_|"Не удалось открыть системный установщик; проверьте разрешение установки из этого источника")?;
    Ok(())
}
#[cfg(not(any(target_os = "windows", target_os = "android")))]
pub fn install(_app: &tauri::AppHandle, _path: &Path, _p: &Pending) -> R<()> {
    Err("Установка не поддерживается".into())
}
#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    fn envelope(product: &str, channel: &str, version: &str) -> (Vec<u8>, String) {
        let key = SigningKey::from_bytes(&[32; 32]);
        let m = Manifest {
            product: product.into(),
            channel: channel.into(),
            version: version.into(),
            notes: "Обновление".into(),
            artifacts: vec![Artifact {
                os: "windows".into(),
                arch: "x86_64".into(),
                url: "https://example.invalid/preview.exe".into(),
                sha256: "a".repeat(64),
                bytes: 10,
            }],
        };
        let data = serde_json::to_vec(&m).unwrap();
        let e = serde_json::json!({"data":STANDARD.encode(&data),"signature":STANDARD.encode(key.sign(&data).to_bytes())});
        (
            serde_json::to_vec(&e).unwrap(),
            STANDARD.encode(key.verifying_key().to_bytes()),
        )
    }
    #[test]
    fn signature_identity_and_version() {
        let (raw, key) = envelope(PRODUCT, CHANNEL, "0.2.0");
        assert!(verified(&raw, &key, "0.1.0", "windows", "x86_64")
            .unwrap()
            .is_some());
        assert!(verified(&raw, &key, "0.2.0", "windows", "x86_64")
            .unwrap()
            .is_none());
        assert!(verified(
            &raw,
            &STANDARD.encode([1; 32]),
            "0.1.0",
            "windows",
            "x86_64"
        )
        .is_err());
        let (raw, key) = envelope("other", CHANNEL, "0.2.0");
        assert!(verified(&raw, &key, "0.1.0", "windows", "x86_64").is_err());
        let (raw, key) = envelope(PRODUCT, "stable", "0.2.0");
        assert!(verified(&raw, &key, "0.1.0", "windows", "x86_64").is_err());
    }
}
