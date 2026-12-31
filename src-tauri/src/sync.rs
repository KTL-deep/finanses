use crate::core::{self, Op, Role, Scope, SyncConfig, R};
use reqwest::{Client, Method, StatusCode, Url};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    time::Duration,
};
const NS: &str = "DAV:";
const OC: &str = "http://owncloud.org/ns";
const PROPS: &str = r#"<?xml version="1.0"?><d:propfind xmlns:d="DAV:" xmlns:oc="http://owncloud.org/ns"><d:prop><d:resourcetype/><oc:permissions/><d:getetag/></d:prop></d:propfind>"#;
#[derive(Serialize)]
pub struct Report {
    pub uploaded: usize,
    pub received: usize,
    pub conflicts: usize,
    pub pending: usize,
}
fn segments(p: &str) -> R<Vec<&str>> {
    let parts: Vec<&str> = p.trim_matches('/').split('/').collect();
    if parts.is_empty()
        || parts.iter().any(|s| {
            s.is_empty()
                || *s == "."
                || *s == ".."
                || s.len() > 128
                || s.chars()
                    .any(|c| c.is_control() || matches!(c, '\\' | '?' | '#' | '%'))
        })
    {
        return Err("Некорректный путь папки".into());
    }
    Ok(parts)
}
pub fn validate(c: &SyncConfig) -> R<()> {
    let u = Url::parse(&c.base).map_err(|_| "Некорректный адрес Nextcloud")?;
    let secure = u.scheme() == "https";
    #[cfg(test)]
    let secure = secure || (u.scheme() == "http" && u.host_str() == Some("127.0.0.1"));
    if !secure
        || u.host().is_none()
        || !u.username().is_empty()
        || u.password().is_some()
        || u.query().is_some()
        || u.fragment().is_some()
    {
        return Err("Укажите HTTPS-адрес Nextcloud без логина и параметров".into());
    }
    if c.username.trim().is_empty()
        || c.password.is_empty()
        || c.username.contains('/')
        || c.username.contains('\\')
    {
        return Err("Введите имя пользователя и пароль приложения".into());
    }
    let paths = [
        segments(&c.shared)?,
        segments(&c.plan)?,
        segments(&c.private)?,
    ];
    for i in 0..3 {
        for j in 0..3 {
            if i != j && paths[i].starts_with(&paths[j]) {
                return Err("Общие, плановые и личные папки должны быть раздельными, не вложенными друг в друга".into());
            }
        }
    }
    if core::key_parse(&c.family_key)? == core::key_parse(&c.private_key)? {
        return Err("Семейный и личный ключи должны различаться".into());
    }
    Ok(())
}
fn client() -> R<Client> {
    Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(8))
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|_| "Не удалось создать HTTPS-клиент".into())
}
fn root(c: &SyncConfig) -> R<Url> {
    let mut u = Url::parse(&c.base).map_err(|_| "Некорректный адрес")?;
    {
        let mut p = u.path_segments_mut().map_err(|_| "Некорректный URL")?;
        p.pop_if_empty();
        p.extend(["remote.php", "dav", "files", &c.username]);
    }
    Ok(u)
}
fn path_url(c: &SyncConfig, parts: &[&str]) -> R<Url> {
    let mut u = root(c)?;
    {
        let mut p = u.path_segments_mut().map_err(|_| "Некорректный URL")?;
        p.extend(parts);
    }
    Ok(u)
}
fn folder<'a>(c: &'a SyncConfig, s: &Scope) -> &'a str {
    match s {
        Scope::Shared => &c.shared,
        Scope::Plan => &c.plan,
        Scope::Private => &c.private,
    }
}
fn key(c: &SyncConfig, s: &Scope) -> R<[u8; 32]> {
    core::key_parse(if *s == Scope::Private {
        &c.private_key
    } else {
        &c.family_key
    })
}
fn req(cl: &Client, c: &SyncConfig, m: &str, url: Url) -> R<reqwest::RequestBuilder> {
    Ok(cl
        .request(
            Method::from_bytes(m.as_bytes()).map_err(|_| "HTTP-метод")?,
            url,
        )
        .basic_auth(&c.username, Some(&c.password)))
}
async fn body(mut r: reqwest::Response, max: usize) -> R<Vec<u8>> {
    if r.content_length().is_some_and(|x| x > max as u64) {
        return Err("Ответ Nextcloud слишком большой".into());
    }
    let mut b = Vec::new();
    while let Some(chunk) = r.chunk().await.map_err(|_| "Ошибка соединения Nextcloud")?
    {
        if b.len() + chunk.len() > max {
            return Err("Ответ Nextcloud слишком большой".into());
        }
        b.extend(chunk);
    }
    Ok(b)
}
struct Listing {
    permissions: String,
    files: BTreeMap<String, Option<String>>,
}
async fn listing(cl: &Client, c: &SyncConfig, url: Url) -> R<Option<Listing>> {
    let r = req(cl, c, "PROPFIND", url.clone())?
        .header("Depth", "1")
        .header("Content-Type", "application/xml")
        .body(PROPS)
        .send()
        .await
        .map_err(|_| "Nextcloud недоступен")?;
    let st = r.status();
    if st == StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if st.as_u16() != 207 {
        return Err(format!("Nextcloud PROPFIND: {}", st.as_u16()));
    }
    let raw = body(r, 8 * 1024 * 1024).await?;
    let xml = std::str::from_utf8(&raw).map_err(|_| "Неверный ответ WebDAV")?;
    let doc = roxmltree::Document::parse(xml).map_err(|_| "Некорректный XML WebDAV")?;
    let mut permission = None;
    let mut files = BTreeMap::new();
    let prefix = format!("{}/", url.path().trim_end_matches('/'));
    for node in doc
        .descendants()
        .filter(|n| n.has_tag_name((NS, "response")))
    {
        let h = node
            .children()
            .find(|n| n.has_tag_name((NS, "href")))
            .and_then(|n| n.text())
            .ok_or("Ответ WebDAV без href")?;
        let href = url.join(h).map_err(|_| "Неверный href")?;
        if href.origin() != url.origin() {
            return Err("Nextcloud вернул другой хост".into());
        }
        let path = href.path();
        if path.trim_end_matches('/') == url.path().trim_end_matches('/') {
            permission = node
                .descendants()
                .find(|n| n.has_tag_name((OC, "permissions")))
                .and_then(|n| n.text())
                .map(str::to_owned);
            continue;
        }
        if let Some(file) = path.strip_prefix(&prefix) {
            if !file.contains('/') && file.ends_with(".fop") {
                let id = file.trim_end_matches(".fop");
                if uuid::Uuid::parse_str(id).is_ok() {
                    let etag = node
                        .descendants()
                        .find(|n| n.has_tag_name((NS, "getetag")))
                        .and_then(|n| n.text())
                        .map(str::to_owned);
                    files.insert(id.to_string(), etag);
                }
            }
        }
    }
    Ok(Some(Listing {
        permissions: permission.ok_or("Nextcloud не подтвердил права папки")?,
        files,
    }))
}
async fn ensure(cl: &Client, c: &SyncConfig, scope: &Scope, role: &Role) -> R<(Url, Listing)> {
    let parts = segments(folder(c, scope))?;
    let url = path_url(c, &parts)?;
    let mut l = listing(cl, c, url.clone()).await?;
    let create = role == &Role::Owner || scope == &Scope::Private;
    if l.is_none() && create {
        for n in 1..=parts.len() {
            let u = path_url(c, &parts[..n])?;
            if listing(cl, c, u.clone()).await?.is_none() {
                let r = req(cl, c, "MKCOL", u)?
                    .send()
                    .await
                    .map_err(|_| "Не удалось создать папку")?;
                if !r.status().is_success() && r.status() != StatusCode::METHOD_NOT_ALLOWED {
                    return Err(format!("Nextcloud MKCOL: {}", r.status().as_u16()));
                }
            }
        }
        l = listing(cl, c, url.clone()).await?
    }
    let l = l.ok_or("Сначала владелец должен открыть доступ к папке Nextcloud")?;
    let write = l.permissions.contains('C');
    if !l.permissions.contains('G') {
        return Err("Нет права чтения папки".into());
    };
    if *role == Role::Partner && *scope == Scope::Plan {
        // Nextcloud marks an incoming share root as removable (D) even when
        // its contents are read-only. Distinguish that mount capability using
        // the authoritative OCS share bitmask, not the ambiguous DAV flag.
        if !l.permissions.contains('S')
            || l.permissions
                .chars()
                .any(|c| matches!(c, 'C' | 'K' | 'W' | 'N' | 'V' | 'R'))
        {
            return Err("Папка бюджета должна быть расшарена только для чтения".into());
        }
        verify_read_only_plan_share(cl, c).await?;
    };
    if !(scope == &Scope::Plan && role == &Role::Partner) && !write {
        return Err("Для этой папки нужно право создавать файлы".into());
    };
    Ok((url, l))
}
fn numeric(v: &serde_json::Value) -> Option<i64> {
    v.as_i64()
        .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
}
fn read_only_share_bitmask(body: &[u8], target: &str) -> bool {
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(body) else {
        return false;
    };
    if !matches!(
        numeric(&value["ocs"]["meta"]["statuscode"]),
        Some(100 | 200)
    ) {
        return false;
    }
    let Some(shares) = value["ocs"]["data"].as_array() else {
        return false;
    };
    let mut matched = false;
    for share in shares {
        if share["file_target"]
            .as_str()
            .map(|s| s.trim_end_matches('/'))
            == Some(target)
        {
            matched = true;
            if numeric(&share["permissions"]) != Some(1) {
                return false;
            }
        }
    }
    matched
}
async fn verify_read_only_plan_share(cl: &Client, c: &SyncConfig) -> R<()> {
    let mut u = Url::parse(&c.base).map_err(|_| "Некорректный адрес Nextcloud")?;
    {
        let mut p = u.path_segments_mut().map_err(|_| "Некорректный URL")?;
        p.pop_if_empty();
        p.extend([
            "ocs",
            "v2.php",
            "apps",
            "files_sharing",
            "api",
            "v1",
            "shares",
        ]);
    }
    u.query_pairs_mut()
        .append_pair("shared_with_me", "true")
        .append_pair("format", "json");
    let mut r = req(cl, c, "GET", u)?
        .header("OCS-APIRequest", "true")
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|_| "Не удалось проверить разрешения общего бюджета")?;
    if !r.status().is_success() {
        return Err("Nextcloud не подтвердил разрешения общего бюджета".into());
    }
    let mut b = Vec::new();
    while let Some(chunk) = r
        .chunk()
        .await
        .map_err(|_| "Ошибка проверки разрешений общего бюджета")?
    {
        if b.len() + chunk.len() > 2 * 1024 * 1024 {
            return Err("Ответ Nextcloud о разрешениях слишком большой".into());
        }
        b.extend(chunk);
    }
    let target = format!("/{}", segments(&c.plan)?.join("/"));
    if !read_only_share_bitmask(&b, &target) {
        return Err("Папка бюджета должна быть явно расшарена участнику только для чтения (без изменения, удаления или повторного доступа)".into());
    }
    Ok(())
}
fn op_url(url: &Url, id: &str) -> R<Url> {
    let mut u = url.clone();
    u.path_segments_mut()
        .map_err(|_| "Некорректный путь")?
        .pop_if_empty()
        .push(&format!("{id}.fop"));
    Ok(u)
}
fn aad(scope: &Scope, id: &str) -> String {
    format!("finanses:op:1:{}:{}", scope.label(), id)
}
async fn fetch_op(cl: &Client, c: &SyncConfig, u: &Url, scope: &Scope, id: &str) -> R<Op> {
    let r = req(cl, c, "GET", op_url(u, id)?)?
        .send()
        .await
        .map_err(|_| "Ошибка чтения Nextcloud")?;
    if r.status() != StatusCode::OK {
        return Err(format!("Nextcloud GET: {}", r.status().as_u16()));
    }
    let raw = body(r, 2 * 1024 * 1024).await?;
    let str = std::str::from_utf8(&raw).map_err(|_| "Повреждённый файл")?;
    let plain = core::open(&key(c, scope)?, &aad(scope, id), str)?;
    let op: Op = serde_json::from_slice(&plain).map_err(|_| "Некорректная операция")?;
    core::validate_op(&op, scope)?;
    if &op.id != id {
        return Err("ID операции не совпадает с файлом".into());
    }
    Ok(op)
}
pub struct ResultSync {
    pub incoming: Vec<Op>,
    pub remote_ids: BTreeSet<String>,
    pub remote_etags: BTreeMap<String, String>,
    pub uploaded: usize,
}
pub async fn sync(
    c: &SyncConfig,
    role: &Role,
    ops: &[Op],
    known_remote: &BTreeSet<String>,
    etags: &BTreeMap<String, String>,
) -> R<ResultSync> {
    validate(c)?;
    let cl = client()?;
    let mut r = ResultSync {
        incoming: vec![],
        remote_ids: BTreeSet::new(),
        remote_etags: BTreeMap::new(),
        uploaded: 0,
    };
    for scope in [Scope::Shared, Scope::Plan, Scope::Private] {
        let (u, l) = ensure(&cl, c, &scope, role).await?;
        for old in ops
            .iter()
            .filter(|o| o.address.scope == scope && known_remote.contains(&o.id))
        {
            if !l.files.contains_key(&old.id) {
                return Err("Операция исчезла из Nextcloud. Локальные данные сохранены; проверьте историю/корзину облака".into());
            }
        }
        for (id, etag) in &l.files {
            if let Some(tag) = etag {
                if known_remote.contains(id)
                    && etags.get(id) == Some(tag)
                    && ops.iter().any(|o| o.id == *id && o.address.scope == scope)
                {
                    r.remote_ids.insert(id.clone());
                    r.remote_etags.insert(id.clone(), tag.clone());
                    continue;
                }
            }
            let op = fetch_op(&cl, c, &u, &scope, id).await?;
            if let Some(old) = ops.iter().find(|x| x.id == op.id) {
                if old != &op {
                    return Err("Операция в облаке была изменена. Синхронизация остановлена".into());
                }
            } else {
                r.incoming.push(op);
            }
            r.remote_ids.insert(id.clone());
            if let Some(tag) = etag {
                r.remote_etags.insert(id.clone(), tag.clone());
            }
        }
        if scope == Scope::Plan && *role == Role::Partner {
            continue;
        }
        for op in ops
            .iter()
            .filter(|o| o.address.scope == scope && !l.files.contains_key(&o.id))
        {
            core::validate_op(op, &scope)?;
            let enc = core::seal(
                &key(c, &scope)?,
                &aad(&scope, &op.id),
                &serde_json::to_vec(op).map_err(|_| "Ошибка сериализации")?,
            )?;
            let resp = req(&cl, c, "PUT", op_url(&u, &op.id)?)?
                .header("If-None-Match", "*")
                .header("Content-Type", "application/octet-stream")
                .body(enc)
                .send()
                .await
                .map_err(|_| "Ошибка записи Nextcloud")?;
            if !resp.status().is_success() && resp.status() != StatusCode::PRECONDITION_FAILED {
                return Err(format!("Nextcloud PUT: {}", resp.status().as_u16()));
            }
            let verify = fetch_op(&cl, c, &u, &scope, &op.id).await?;
            if &verify != op {
                return Err("Nextcloud вернул другую операцию".into());
            }
            r.remote_ids.insert(op.id.clone());
            r.uploaded += 1;
        }
    }
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{self, Role, Vault};
    use serde_json::json;
    use std::collections::BTreeMap;
    use std::{
        io::{Read, Write},
        net::{TcpListener, TcpStream},
        sync::{
            atomic::{AtomicBool, Ordering},
            Arc, Mutex,
        },
        thread,
    };
    struct Mock {
        base: String,
        files: Arc<Mutex<BTreeMap<String, Vec<u8>>>>,
        stop: Arc<AtomicBool>,
    }
    impl Drop for Mock {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            let _ = TcpStream::connect(self.base.trim_start_matches("http://"));
        }
    }
    fn mock() -> Mock {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let files = Arc::new(Mutex::new(BTreeMap::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let (f, s) = (files.clone(), stop.clone());
        thread::spawn(move || {
            for stream in l.incoming() {
                if s.load(Ordering::Relaxed) {
                    break;
                }
                if let Ok(mut stream) = stream {
                    let f = f.clone();
                    thread::spawn(move || {
                        let _ = serve(&mut stream, &f);
                    });
                }
            }
        });
        Mock { base, files, stop }
    }
    fn respond(stream: &mut TcpStream, status: &str, body: &[u8]) -> std::io::Result<()> {
        write!(stream,"HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\nContent-Type: application/xml\r\n\r\n",body.len())?;
        stream.write_all(body)
    }
    fn serve(stream: &mut TcpStream, db: &Mutex<BTreeMap<String, Vec<u8>>>) -> std::io::Result<()> {
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        let mut data = vec![];
        let mut buf = [0; 4096];
        let split;
        loop {
            let n = stream.read(&mut buf)?;
            if n == 0 {
                return Ok(());
            }
            data.extend_from_slice(&buf[..n]);
            if let Some(i) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                split = i + 4;
                break;
            }
            if data.len() > 65536 {
                return Ok(());
            }
        }
        let headers = String::from_utf8_lossy(&data[..split]).to_string();
        let mut it = headers.lines();
        let first = it.next().unwrap();
        let v: Vec<_> = first.split_whitespace().collect();
        let method = v[0];
        let path = v[1];
        let mut len = 0;
        let mut auth = "";
        for line in it {
            if let Some((k, val)) = line.split_once(':') {
                if k.eq_ignore_ascii_case("content-length") {
                    len = val.trim().parse().unwrap_or(0)
                }
                if k.eq_ignore_ascii_case("authorization") {
                    auth = val.trim()
                }
            }
        }
        while data.len() < split + len {
            let n = stream.read(&mut buf)?;
            if n == 0 {
                break;
            }
            data.extend_from_slice(&buf[..n]);
        }
        if path.starts_with("/ocs/v2.php/apps/files_sharing/api/v1/shares?") {
            if auth != "Basic cGFydG5lcjp0ZXN0" {
                return respond(stream, "401 Unauthorized", b"");
            }
            return respond(stream,"200 OK",br#"{"ocs":{"meta":{"statuscode":200},"data":[{"file_target":"/plan","permissions":1},{"file_target":"/shared","permissions":5}]}}"#);
        }
        let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
        if parts.len() < 5 {
            return respond(stream, "404 Not Found", b"");
        }
        let user = parts[3];
        let fld = parts[4];
        let expected = if user == "owner" {
            "Basic b3duZXI6dGVzdA=="
        } else if user == "partner" {
            "Basic cGFydG5lcjp0ZXN0"
        } else {
            "bad"
        };
        if auth != expected {
            return respond(stream, "401 Unauthorized", b"");
        }
        let ns = match fld {
            "shared" => "shared",
            "plan" => "plan",
            "private" => user,
            _ => return respond(stream, "404 Not Found", b""),
        };
        let read_only = fld == "plan" && user == "partner";
        let mut db = db.lock().unwrap();
        match method {
            "PROPFIND" => {
                let base = path.trim_end_matches('/');
                let perm = if read_only { "SGD" } else { "GCK" };
                let mut xml = format!(
                    r#"<d:multistatus xmlns:d="DAV:" xmlns:oc="http://owncloud.org/ns"><d:response><d:href>{base}/</d:href><d:propstat><d:prop><oc:permissions>{perm}</oc:permissions><d:resourcetype><d:collection/></d:resourcetype></d:prop><d:status>HTTP/1.1 200 OK</d:status></d:propstat></d:response>"#
                );
                for key in db.keys() {
                    if let Some(file) = key.strip_prefix(&format!("{ns}/")) {
                        xml.push_str(&format!(
                            "<d:response><d:href>{base}/{file}</d:href></d:response>"
                        ));
                    }
                }
                xml.push_str("</d:multistatus>");
                respond(stream, "207 Multi-Status", xml.as_bytes())
            }
            "PUT" => {
                if read_only {
                    return respond(stream, "403 Forbidden", b"");
                }
                let key = format!("{ns}/{}", parts.get(5).unwrap_or(&""));
                if db.contains_key(&key) {
                    return respond(stream, "412 Precondition Failed", b"");
                }
                db.insert(key, data[split..split + len].to_vec());
                respond(stream, "201 Created", b"")
            }
            "GET" => {
                let key = format!("{ns}/{}", parts.get(5).unwrap_or(&""));
                if let Some(b) = db.get(&key) {
                    respond(stream, "200 OK", b)
                } else {
                    respond(stream, "404 Not Found", b"")
                }
            }
            _ => respond(stream, "405 Method Not Allowed", b""),
        }
    }
    fn cfg(m: &Mock, user: &str, family: &str, private: &str) -> SyncConfig {
        SyncConfig {
            base: m.base.clone(),
            username: user.into(),
            password: "test".into(),
            shared: "shared".into(),
            plan: "plan".into(),
            private: "private".into(),
            family_key: family.into(),
            private_key: private.into(),
            automatic: true,
        }
    }
    async fn round(v: &mut Vault, c: &SyncConfig) {
        let r = sync(c, &v.role, &v.ops, &v.remote_ids, &v.remote_etags)
            .await
            .unwrap();
        core::merge(v, r.incoming).unwrap();
        v.remote_ids.extend(r.remote_ids);
        v.remote_etags.extend(r.remote_etags);
    }
    #[test]
    fn nextcloud_read_only_mount_bitmask() {
        let valid=br#"{"ocs":{"meta":{"statuscode":200},"data":[{"file_target":"/Plan","permissions":1}]}}"#;
        assert!(read_only_share_bitmask(valid, "/Plan"));
        assert!(!read_only_share_bitmask(valid, "/Other"));
        let delete=br#"{"ocs":{"meta":{"statuscode":200},"data":[{"file_target":"/Plan","permissions":9}]}}"#;
        assert!(!read_only_share_bitmask(delete, "/Plan"));
        let duplicate=br#"{"ocs":{"meta":{"statuscode":200},"data":[{"file_target":"/Plan","permissions":1},{"file_target":"/Plan","permissions":5}]}}"#;
        assert!(!read_only_share_bitmask(duplicate, "/Plan"));
        assert!(!read_only_share_bitmask(b"not json", "/Plan"));
    }
    #[tokio::test]
    async fn two_clients_webdav() {
        let m = mock();
        let family = core::key_text();
        let ca = cfg(&m, "owner", &family, &core::key_text());
        let cb = cfg(&m, "partner", &family, &core::key_text());
        let mut a = Vault::fresh("Owner".into(), Role::Owner);
        let mut b = Vault::fresh("Partner".into(), Role::Partner);
        let mut n = core::empty();
        n["groceries"] = json!([{"id":"shared-x","name":"Synthetic","amount":10,"done":true}]);
        n["goals"] = json!([{"id":"secret-a","name":"Never share this private test","isSecret":true,"target":120,"months":12,"saved":0}]);
        core::save(&mut a, "2026-01", &core::empty(), &n).unwrap();
        round(&mut a, &ca).await;
        round(&mut b, &cb).await;
        assert!(!core::get(&b, "2026-01")
            .unwrap()
            .to_string()
            .contains("Never share"));
        let ba = core::get(&a, "2026-01").unwrap();
        let bb = core::get(&b, "2026-01").unwrap();
        let mut na = ba.clone();
        let mut nb = bb.clone();
        na["groceries"] = json!([{"id":"shared-x","name":"Synthetic","amount":12,"done":true},{"id":"a","name":"A","amount":1,"done":false}]);
        nb["groceries"] = json!([{"id":"shared-x","name":"Synthetic","amount":13,"done":true},{"id":"b","name":"B","amount":2,"done":false}]);
        core::save(&mut a, "2026-01", &ba, &na).unwrap();
        core::save(&mut b, "2026-01", &bb, &nb).unwrap();
        round(&mut a, &ca).await;
        round(&mut b, &cb).await;
        round(&mut a, &ca).await;
        assert_eq!(
            core::get(&a, "2026-01").unwrap()["groceries"],
            core::get(&b, "2026-01").unwrap()["groceries"]
        );
        assert_eq!(
            core::get(&a, "2026-01").unwrap()["groceries"]
                .as_array()
                .unwrap()
                .len(),
            3
        );
        assert_eq!(core::reduce(&a.ops).conflicts.len(), 1);
        let id = core::reduce(&a.ops)
            .conflicts
            .keys()
            .next()
            .unwrap()
            .clone();
        core::resolve(&mut a, &id, true).unwrap();
        round(&mut a, &ca).await;
        round(&mut b, &cb).await;
        assert!(core::reduce(&b.ops).conflicts.is_empty());
        assert!(m
            .files
            .lock()
            .unwrap()
            .iter()
            .all(|(_, data)| !String::from_utf8_lossy(data).contains("Never share")));
        let mut bad = cb.clone();
        bad.family_key = core::key_text();
        assert!(sync(&bad, &b.role, &b.ops, &b.remote_ids, &BTreeMap::new())
            .await
            .is_err());
        let mut bad = cb.clone();
        bad.password = "invalid".into();
        assert!(sync(&bad, &b.role, &b.ops, &b.remote_ids, &BTreeMap::new())
            .await
            .is_err());
        let removed = m
            .files
            .lock()
            .unwrap()
            .keys()
            .find(|k| k.starts_with("shared/"))
            .cloned()
            .unwrap();
        m.files.lock().unwrap().remove(&removed);
        assert!(sync(&ca, &a.role, &a.ops, &a.remote_ids, &a.remote_etags)
            .await
            .is_err());
    }

    // Run only against the separately created local disposable Nextcloud instance.
    #[tokio::test]
    #[ignore = "requires isolated loopback Nextcloud QA"]
    async fn real_nextcloud_disposable() {
        let base = "http://127.0.0.1:18080".to_string();
        let family = core::key_text();
        let owner_pw = std::env::var("FINQA_OWNER_PW").expect("synthetic owner password");
        let partner_pw = std::env::var("FINQA_PARTNER_PW").expect("synthetic partner password");
        let config = |user: &str, password: String, private: String| SyncConfig {
            base: base.clone(),
            username: user.into(),
            password,
            shared: "Finanses-shared".into(),
            plan: "Finanses-plan".into(),
            private: "Finanses-private".into(),
            family_key: family.clone(),
            private_key: private,
            automatic: true,
        };
        let ca = config("finqaowner", owner_pw, core::key_text());
        let cb = config("finqapartner", partner_pw, core::key_text());
        let mut a = Vault::fresh("QA Owner".into(), Role::Owner);
        let mut b = Vault::fresh("QA Partner".into(), Role::Partner);
        let mut n = core::empty();
        n["groceries"] = json!([{"id":"shared-x","name":"Synthetic","amount":10,"done":true}]);
        n["goals"] = json!([{"id":"private-x","name":"Never share live QA secret","isSecret":true,"target":120,"months":12,"saved":0}]);
        core::save(&mut a, "2026-01", &core::empty(), &n).unwrap();
        let cl = client().unwrap();
        for (c, role, scope) in [
            (&ca, &Role::Owner, &Scope::Shared),
            (&ca, &Role::Owner, &Scope::Plan),
            (&ca, &Role::Owner, &Scope::Private),
            (&cb, &Role::Partner, &Scope::Shared),
            (&cb, &Role::Partner, &Scope::Plan),
        ] {
            let (_, list) = ensure(&cl, c, scope, role)
                .await
                .expect("Nextcloud role and permissions");
            println!(
                "scope={} role={:?} permissions={}",
                scope.label(),
                role,
                list.permissions
            );
        }
        round(&mut a, &ca).await;
        round(&mut b, &cb).await;
        let ba = core::get(&a, "2026-01").unwrap();
        let bb = core::get(&b, "2026-01").unwrap();
        assert_eq!(bb["groceries"][0]["amount"], 10);
        assert!(!bb.to_string().contains("Never share"));
        let mut aa = ba.clone();
        aa["groceries"][0]["amount"] = json!(12);
        let mut bn = bb.clone();
        bn["groceries"][0]["amount"] = json!(20);
        core::save(&mut a, "2026-01", &ba, &aa).unwrap();
        core::save(&mut b, "2026-01", &bb, &bn).unwrap();
        round(&mut a, &ca).await;
        round(&mut b, &cb).await;
        round(&mut a, &ca).await;
        assert!(!core::reduce(&a.ops).conflicts.is_empty());
        let id = core::reduce(&a.ops)
            .conflicts
            .keys()
            .next()
            .unwrap()
            .clone();
        core::resolve(&mut a, &id, true).unwrap();
        round(&mut a, &ca).await;
        round(&mut b, &cb).await;
        assert!(core::reduce(&b.ops).conflicts.is_empty());
        assert_eq!(
            core::get(&a, "2026-01").unwrap()["groceries"],
            core::get(&b, "2026-01").unwrap()["groceries"]
        );
        let base_b = core::get(&b, "2026-01").unwrap();
        let mut deleted = base_b.clone();
        deleted["groceries"] = json!([]);
        core::save(&mut b, "2026-01", &base_b, &deleted).unwrap();
        round(&mut b, &cb).await;
        round(&mut a, &ca).await;
        assert_eq!(core::get(&a, "2026-01").unwrap()["groceries"], json!([]));
        let r = sync(&ca, &a.role, &a.ops, &a.remote_ids, &a.remote_etags)
            .await
            .unwrap();
        assert_eq!(r.uploaded, 0);
        assert!(r.incoming.is_empty());
        let mut wrong = cb.clone();
        wrong.family_key = core::key_text();
        assert!(
            sync(&wrong, &b.role, &b.ops, &b.remote_ids, &BTreeMap::new())
                .await
                .is_err()
        );
        let mut wrong = cb.clone();
        wrong.password = "invalid-synthetic".into();
        assert!(
            sync(&wrong, &b.role, &b.ops, &b.remote_ids, &BTreeMap::new())
                .await
                .is_err()
        );
        println!("Real Nextcloud: two accounts, distinct roles, private isolation, concurrent conflict/resolution, deletion, idempotent ETag sync, wrong key and auth verified");
    }
}
