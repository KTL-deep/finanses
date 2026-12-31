use aes_gcm::{
    aead::{Aead, Payload},
    Aes256Gcm, KeyInit, Nonce,
};
use argon2::Argon2;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine as _};
use rand::{rngs::OsRng, RngCore};
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use uuid::Uuid;
use zeroize::Zeroizing;
pub type R<T> = Result<T, String>;
fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}
fn rand_array<const N: usize>() -> [u8; N] {
    let mut b = [0; N];
    OsRng.fill_bytes(&mut b);
    b
}
pub fn key_text() -> String {
    B64.encode(rand_array::<32>())
}
pub fn key_parse(t: &str) -> R<[u8; 32]> {
    let raw = B64
        .decode(t.trim())
        .map_err(|_| "Некорректный ключ".to_string())?;
    raw.try_into().map_err(|_| "Некорректный ключ".into())
}
fn password_key(p: &str, salt: &[u8]) -> R<Zeroizing<[u8; 32]>> {
    let mut out = Zeroizing::new([0; 32]);
    Argon2::default()
        .hash_password_into(p.as_bytes(), salt, &mut *out)
        .map_err(|_| "Не удалось получить ключ".to_string())?;
    Ok(out)
}
fn strong(p: &str) -> R<()> {
    if p.chars().count() < 12 || p.len() > 256 {
        Err("Пароль: не менее 12 символов".into())
    } else {
        Ok(())
    }
}
pub fn seal(key: &[u8; 32], aad: &str, bytes: &[u8]) -> R<String> {
    let n = rand_array::<12>();
    let c = Aes256Gcm::new_from_slice(key).map_err(err)?;
    let enc = c
        .encrypt(
            Nonce::from_slice(&n),
            Payload {
                msg: bytes,
                aad: aad.as_bytes(),
            },
        )
        .map_err(|_| "Ошибка шифрования".to_string())?;
    let mut all = n.to_vec();
    all.extend(enc);
    Ok(B64.encode(all))
}
pub fn open(key: &[u8; 32], aad: &str, text: &str) -> R<Vec<u8>> {
    let b = B64
        .decode(text)
        .map_err(|_| "Повреждённые данные".to_string())?;
    if b.len() < 28 {
        return Err("Повреждённые данные".into());
    }
    let c = Aes256Gcm::new_from_slice(key).map_err(err)?;
    c.decrypt(
        Nonce::from_slice(&b[..12]),
        Payload {
            msg: &b[12..],
            aad: aad.as_bytes(),
        },
    )
    .map_err(|_| "Неверный пароль, ключ или повреждение данных".into())
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Owner,
    Partner,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    Shared,
    Plan,
    Private,
}
impl Scope {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Shared => "shared",
            Self::Plan => "plan",
            Self::Private => "private",
        }
    }
}
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Address {
    pub scope: Scope,
    pub month: String,
    pub section: String,
    pub id: String,
}
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Op {
    pub id: String,
    pub actor: String,
    pub seq: u64,
    pub address: Address,
    pub before: Option<Value>,
    pub after: Option<Value>,
    pub resolves: Option<String>,
}
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Conflict {
    pub id: String,
    pub address: Address,
    pub current: Option<Value>,
    pub incoming: Option<Value>,
}
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct SyncConfig {
    pub base: String,
    pub username: String,
    pub password: String,
    pub shared: String,
    pub plan: String,
    pub private: String,
    pub family_key: String,
    pub private_key: String,
    pub automatic: bool,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Vault {
    pub schema: u32,
    pub name: String,
    pub role: Role,
    pub actor: String,
    pub ops: Vec<Op>,
    pub remote_ids: BTreeSet<String>,
    #[serde(default)]
    pub remote_etags: BTreeMap<String, String>,
    pub config: Option<SyncConfig>,
    pub last_sync: Option<u64>,
    #[serde(default)]
    pub import_ids: BTreeSet<String>,
}
impl Vault {
    pub fn fresh(name: String, role: Role) -> Self {
        Self {
            schema: 1,
            name,
            role,
            actor: Uuid::new_v4().to_string(),
            ops: vec![],
            remote_ids: BTreeSet::new(),
            remote_etags: BTreeMap::new(),
            config: None,
            last_sync: None,
            import_ids: BTreeSet::new(),
        }
    }
}
#[derive(Serialize, Deserialize)]
struct Meta {
    salt: String,
    wrapped: String,
    recovery: String,
}
pub struct Session {
    pub key: Zeroizing<[u8; 32]>,
    pub vault: Vault,
}
impl Session {
    pub fn persist(&self, path: &Path) -> R<()> {
        let c = db(path)?;
        let body = seal(
            &self.key,
            "finanses:vault:1",
            &serde_json::to_vec(&self.vault).map_err(err)?,
        )?;
        c.execute(
            "INSERT INTO vault VALUES (1,?1) ON CONFLICT(id) DO UPDATE SET data=excluded.data",
            [body],
        )
        .map_err(err)?;
        Ok(())
    }
}
fn db(path: &Path) -> R<Connection> {
    let c = Connection::open(path).map_err(err)?;
    c.execute_batch("PRAGMA journal_mode=DELETE; PRAGMA synchronous=FULL; CREATE TABLE IF NOT EXISTS meta(id INTEGER PRIMARY KEY CHECK(id=1), data TEXT NOT NULL); CREATE TABLE IF NOT EXISTS vault(id INTEGER PRIMARY KEY CHECK(id=1),data TEXT NOT NULL);").map_err(err)?;
    Ok(c)
}
fn meta(c: &Connection) -> R<Option<Meta>> {
    let s: Option<String> = c
        .query_row("SELECT data FROM meta WHERE id=1", [], |r| r.get(0))
        .optional()
        .map_err(err)?;
    s.map(|m| serde_json::from_str(&m).map_err(err)).transpose()
}
pub fn exists(path: &Path) -> R<bool> {
    Ok(meta(&db(path)?)?.is_some())
}
pub fn setup(path: &Path, name: String, role: Role, password: &str) -> R<(Session, String)> {
    strong(password)?;
    if name.trim().is_empty() || name.len() > 100 {
        return Err("Введите имя".into());
    }
    let mut c = db(path)?;
    if meta(&c)?.is_some() {
        return Err("Хранилище уже создано".into());
    }
    let key = Zeroizing::new(rand_array::<32>());
    let recovery = Zeroizing::new(rand_array::<32>());
    let salt = rand_array::<16>();
    let pk = password_key(password, &salt)?;
    let v = Vault::fresh(name.trim().to_owned(), role);
    let m = Meta {
        salt: B64.encode(salt),
        wrapped: seal(&pk, "finanses:local-key:1", &*key)?,
        recovery: seal(&recovery, "finanses:recovery:1", &*key)?,
    };
    let vbody = seal(
        &key,
        "finanses:vault:1",
        &serde_json::to_vec(&v).map_err(err)?,
    )?;
    let tx = c.transaction().map_err(err)?;
    tx.execute(
        "INSERT INTO meta VALUES (1,?1)",
        [serde_json::to_string(&m).map_err(err)?],
    )
    .map_err(err)?;
    tx.execute("INSERT INTO vault VALUES (1,?1)", [vbody])
        .map_err(err)?;
    tx.commit().map_err(err)?;
    Ok((Session { key, vault: v }, B64.encode(*recovery)))
}
fn load_session(c: &Connection, raw: Vec<u8>) -> R<Session> {
    let key = Zeroizing::new(<[u8; 32]>::try_from(raw).map_err(|_| "Ключ повреждён")?);
    let body: String = c
        .query_row("SELECT data FROM vault WHERE id=1", [], |r| r.get(0))
        .map_err(err)?;
    let vault: Vault =
        serde_json::from_slice(&open(&key, "finanses:vault:1", &body)?).map_err(err)?;
    if vault.schema != 1 {
        return Err("Версия хранилища не поддерживается".into());
    }
    Ok(Session { key, vault })
}
pub fn unlock(path: &Path, p: &str) -> R<Session> {
    let c = db(path)?;
    let m = meta(&c)?.ok_or("Хранилище не создано")?;
    let salt = B64.decode(m.salt).map_err(err)?;
    let pk = password_key(p, &salt)?;
    load_session(&c, open(&pk, "finanses:local-key:1", &m.wrapped)?)
}
pub fn change_password(path: &Path, old: &str, new: &str) -> R<()> {
    strong(new)?;
    let s = unlock(path, old)?;
    rewrap(path, &s.key, new)
}
fn rewrap(path: &Path, key: &[u8; 32], new: &str) -> R<()> {
    let c = db(path)?;
    let mut m = meta(&c)?.ok_or("Хранилище не создано")?;
    let salt = rand_array::<16>();
    m.salt = B64.encode(salt);
    m.wrapped = seal(&*password_key(new, &salt)?, "finanses:local-key:1", key)?;
    c.execute(
        "UPDATE meta SET data=?1 WHERE id=1",
        [serde_json::to_string(&m).map_err(err)?],
    )
    .map_err(err)?;
    Ok(())
}
pub fn recover(path: &Path, recovery: &str, new: &str) -> R<Session> {
    strong(new)?;
    let c = db(path)?;
    let m = meta(&c)?.ok_or("Хранилище не создано")?;
    let s = load_session(
        &c,
        open(&key_parse(recovery)?, "finanses:recovery:1", &m.recovery)?,
    )?;
    rewrap(path, &s.key, new)?;
    Ok(s)
}
pub fn export_encrypted(path: &Path) -> R<String> {
    let c = db(path)?;
    let m: String = c
        .query_row("SELECT data FROM meta WHERE id=1", [], |r| r.get(0))
        .map_err(err)?;
    let v: String = c
        .query_row("SELECT data FROM vault WHERE id=1", [], |r| r.get(0))
        .map_err(err)?;
    Ok(json!({"format":"finanses-vault-1","meta":serde_json::from_str::<Value>(&m).map_err(err)? ,"vault":v}).to_string())
}
pub fn restore_encrypted(path: &Path, backup: &str, password: &str) -> R<Session> {
    let value: Value = serde_json::from_str(backup).map_err(err)?;
    if value["format"] != "finanses-vault-1" {
        return Err("Неподдерживаемый формат".into());
    }
    let m: Meta = serde_json::from_value(value["meta"].clone()).map_err(err)?;
    let body = value["vault"].as_str().ok_or("Данные отсутствуют")?;
    let pk = password_key(password, &B64.decode(&m.salt).map_err(err)?)?;
    let raw = open(&pk, "finanses:local-key:1", &m.wrapped)?;
    let key = Zeroizing::new(<[u8; 32]>::try_from(raw).map_err(|_| "Ключ повреждён")?);
    let mut vault: Vault =
        serde_json::from_slice(&open(&key, "finanses:vault:1", body)?).map_err(err)?;
    if vault.schema != 1 {
        return Err("Версия хранилища не поддерживается".into());
    }
    vault.actor = Uuid::new_v4().to_string();
    if let Some(c) = vault.config.as_mut() {
        c.password.clear();
        c.automatic = false;
    }
    let newbody = seal(
        &key,
        "finanses:vault:1",
        &serde_json::to_vec(&vault).map_err(err)?,
    )?;
    let mut c = db(path)?;
    if meta(&c)?.is_some() {
        return Err("Восстановление только в пустое хранилище".into());
    }
    let tx = c.transaction().map_err(err)?;
    tx.execute(
        "INSERT INTO meta VALUES(1,?1)",
        [serde_json::to_string(&m).map_err(err)?],
    )
    .map_err(err)?;
    tx.execute("INSERT INTO vault VALUES(1,?1)", [newbody])
        .map_err(err)?;
    tx.commit().map_err(err)?;
    Ok(Session { key, vault })
}

pub fn month_ok(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 7
        && b[..4].iter().all(u8::is_ascii_digit)
        && b[4] == b'-'
        && (s[5..].parse::<u8>().is_ok_and(|m| (1..=12).contains(&m)))
}
fn allowed(a: &Address) -> bool {
    if !month_ok(&a.month) || a.id.len() > 160 {
        return false;
    }
    match a.scope {
        Scope::Shared => matches!(
            a.section.as_str(),
            "groceries"
                | "wants"
                | "unplanned"
                | "creditCard"
                | "memos"
                | "groceryTags"
                | "wantsTags"
        ),
        Scope::Plan => matches!(
            a.section.as_str(),
            "incomes" | "fixed" | "distPct" | "goals" | "privateReserve"
        ),
        Scope::Private => a.section == "goals",
    }
}
fn writable(role: &Role, scope: &Scope) -> bool {
    *role == Role::Owner || *scope != Scope::Plan
}
fn id(v: &Value) -> R<String> {
    let id = v.get("id").ok_or("У записи отсутствует ID")?;
    match id {
        Value::String(s) => Ok(s.clone()),
        Value::Number(n) => Ok(n.to_string()),
        _ => Err("Неверный ID".into()),
    }
}
fn array_section(s: &str) -> bool {
    matches!(s, "groceries" | "wants" | "unplanned" | "goals")
}
fn scope_for(section: &str, v: &Value) -> Scope {
    match section {
        "incomes" | "fixed" | "distPct" | "privateReserve" => Scope::Plan,
        "goals" => {
            if v.get("isSecret").and_then(Value::as_bool) == Some(true) {
                Scope::Private
            } else {
                Scope::Plan
            }
        }
        _ => Scope::Shared,
    }
}
fn flatten(month: &str, st: &Value, role: &Role) -> R<BTreeMap<Address, Value>> {
    if !month_ok(month) || !st.is_object() {
        return Err("Неверный месяц или формат плана".into());
    }
    let mut m = BTreeMap::new();
    for sec in [
        "incomes",
        "fixed",
        "distPct",
        "creditCard",
        "groceries",
        "wants",
        "unplanned",
        "goals",
        "memos",
        "groceryTags",
        "wantsTags",
    ] {
        let Some(v) = st.get(sec) else { continue };
        if array_section(sec) {
            let arr = v.as_array().ok_or("Неверный список")?;
            for item in arr {
                let i = id(item)?;
                if i == "__reserve" {
                    continue;
                }
                let scope = scope_for(sec, item);
                if !writable(role, &scope) {
                    continue;
                }
                let a = Address {
                    scope,
                    month: month.into(),
                    section: sec.into(),
                    id: i,
                };
                if !allowed(&a) || m.insert(a, item.clone()).is_some() {
                    return Err("Повторяющийся или неверный ID".into());
                }
            }
        } else {
            let scope = scope_for(sec, v);
            if !writable(role, &scope) {
                continue;
            }
            if matches!(sec, "incomes" | "fixed" | "distPct" | "creditCard") {
                let obj = v.as_object().ok_or("Неверный раздел")?;
                for (k, value) in obj {
                    m.insert(
                        Address {
                            scope: scope.clone(),
                            month: month.into(),
                            section: sec.into(),
                            id: k.clone(),
                        },
                        value.clone(),
                    );
                }
            } else {
                m.insert(
                    Address {
                        scope,
                        month: month.into(),
                        section: sec.into(),
                        id: String::new(),
                    },
                    v.clone(),
                );
            }
        }
    }
    if *role == Role::Owner {
        let mut reserve = 0.0;
        for v in st
            .get("goals")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if v["isSecret"].as_bool() == Some(true) {
                let target = v["target"].as_f64().unwrap_or(0.0);
                let months = v["months"].as_f64().filter(|x| *x > 0.0).unwrap_or(12.0);
                reserve += (target / months).round();
            }
        }
        m.insert(
            Address {
                scope: Scope::Plan,
                month: month.into(),
                section: "privateReserve".into(),
                id: String::new(),
            },
            json!(reserve),
        );
    }
    Ok(m)
}
pub fn empty() -> Value {
    json!({"incomes":{"tAdv":0,"tSal":0,"lAdv":0,"lSal":0,"extraAdv":0,"extraSal":0},"fixed":{"comm":0,"rent":0},"creditCard":{"amount":0,"phase":"salary","isPaid":false,"paidDate":""},"distPct":{"groc":55,"wants":20,"unplan":10,"save":15},"goals":[],"groceries":[],"wants":[],"unplanned":[],"memos":"","groceryTags":[],"wantsTags":[]})
}
#[derive(Default)]
pub struct Reduced {
    pub rows: BTreeMap<Address, Value>,
    pub conflicts: BTreeMap<String, Conflict>,
}
pub fn reduce(ops: &[Op]) -> Reduced {
    let mut out = Reduced::default();
    let mut sorted: Vec<_> = ops.iter().collect();
    sorted.sort_by(|a, b| (&a.seq, &a.actor, &a.id).cmp(&(&b.seq, &b.actor, &b.id)));
    for op in sorted {
        let cur = out.rows.get(&op.address).cloned();
        if cur == op.before || cur == op.after {
            if let Some(v) = &op.after {
                out.rows.insert(op.address.clone(), v.clone());
            } else {
                out.rows.remove(&op.address);
            }
            if let Some(r) = &op.resolves {
                if out
                    .conflicts
                    .get(r)
                    .is_some_and(|c| c.address == op.address)
                {
                    out.conflicts.remove(r);
                }
            }
        } else {
            out.conflicts.insert(
                op.id.clone(),
                Conflict {
                    id: op.id.clone(),
                    address: op.address.clone(),
                    current: cur,
                    incoming: op.after.clone(),
                },
            );
        }
    }
    out
}
fn state_from(rows: &BTreeMap<Address, Value>, month: &str, role: &Role) -> Value {
    let mut st = empty();
    let mut reserve = 0f64;
    for (a, v) in rows {
        if a.month != month {
            continue;
        }
        if a.section == "privateReserve" {
            reserve = v.as_f64().unwrap_or(0.0);
            continue;
        }
        if array_section(&a.section) {
            if a.scope == Scope::Private
                && *role == Role::Partner
                && v["isSecret"].as_bool() != Some(true)
            {
                continue;
            }
            st[&a.section].as_array_mut().unwrap().push(v.clone());
        } else if a.id.is_empty() {
            st[&a.section] = v.clone();
        } else {
            st[&a.section][&a.id] = v.clone();
        }
    }
    if *role == Role::Partner && reserve > 0.0 {
        st["goals"].as_array_mut().unwrap().push(json!({"id":"__reserve","name":"Личные накопления (резерв)","target":reserve,"months":1,"saved":0,"isSecret":false}));
    }
    st
}
pub fn get(v: &Vault, month: &str) -> R<Value> {
    if !month_ok(month) {
        return Err("Неверный месяц".into());
    }
    let r = reduce(&v.ops);
    let mut rows = r.rows.clone();
    for scope in [Scope::Shared, Scope::Plan, Scope::Private] {
        if v.ops
            .iter()
            .any(|o| o.address.month == month && o.address.scope == scope)
        {
            continue;
        }
        let Some(prev) = v
            .ops
            .iter()
            .filter(|o| o.address.scope == scope && o.address.month.as_str() < month)
            .map(|o| o.address.month.clone())
            .max()
        else {
            continue;
        };
        for (a, value) in r
            .rows
            .iter()
            .filter(|(a, _)| a.month == prev && a.scope == scope)
        {
            let mut val = value.clone();
            let carry = match scope {
                Scope::Plan => true,
                Scope::Private => a.section == "goals",
                Scope::Shared => match a.section.as_str() {
                    "groceryTags" | "wantsTags" => true,
                    "groceries" => {
                        let yes = val["pinned"].as_bool() == Some(true);
                        if yes {
                            val["done"] = json!(false);
                        }
                        yes
                    }
                    "wants" => val["done"].as_bool() != Some(true),
                    _ => false,
                },
            };
            if carry {
                let mut fresh = a.clone();
                fresh.month = month.into();
                rows.insert(fresh, val);
            }
        }
    }
    Ok(state_from(&rows, month, &v.role))
}
pub fn stats(v: &Vault) -> Vec<Value> {
    let r = reduce(&v.ops);
    let months = r
        .rows
        .keys()
        .map(|a| a.month.clone())
        .collect::<BTreeSet<_>>();
    months
        .into_iter()
        .filter_map(|month| {
            get(v, &month)
                .ok()
                .map(|state| json!({"month":month,"state":state,"updatedAt":""}))
        })
        .collect()
}
fn append(
    v: &mut Vault,
    address: Address,
    before: Option<Value>,
    after: Option<Value>,
    resolves: Option<String>,
) {
    let seq = v.ops.iter().map(|o| o.seq).max().unwrap_or(0) + 1;
    v.ops.push(Op {
        id: Uuid::new_v4().to_string(),
        actor: v.actor.clone(),
        seq,
        address,
        before,
        after,
        resolves,
    });
}
pub fn save(v: &mut Vault, month: &str, base: &Value, next: &Value) -> R<usize> {
    let a = flatten(month, base, &v.role)?;
    let b = flatten(month, next, &v.role)?;
    let rows = reduce(&v.ops).rows;
    let keys = a.keys().chain(b.keys()).cloned().collect::<BTreeSet<_>>();
    let empty = flatten(month, &empty(), &v.role)?;
    let new_scopes = [Scope::Shared, Scope::Plan, Scope::Private]
        .into_iter()
        .filter(|s| {
            !v.ops
                .iter()
                .any(|o| o.address.month == month && o.address.scope == *s)
        })
        .collect::<BTreeSet<_>>();
    let mut n = 0;
    for k in keys {
        let fresh = new_scopes.contains(&k.scope);
        if a.get(&k) != b.get(&k) || (fresh && b.contains_key(&k)) {
            let before = a.get(&k).cloned();
            let cur = rows.get(&k).cloned();
            let effective = if cur.is_none() && (fresh || before == empty.get(&k).cloned()) {
                None
            } else {
                before
            };
            append(v, k.clone(), effective, b.get(&k).cloned(), None);
            n += 1;
        }
    }
    for tag in ["groceryTags", "wantsTags"] {
        let addr = Address {
            scope: Scope::Shared,
            month: month.into(),
            section: tag.into(),
            id: String::new(),
        };
        if a.get(&addr) != b.get(&addr) {
            let future = rows
                .keys()
                .filter(|a| {
                    a.scope == Scope::Shared && a.month.as_str() > month && a.section == tag
                })
                .cloned()
                .collect::<Vec<_>>();
            for f in future {
                append(
                    v,
                    f.clone(),
                    rows.get(&f).cloned(),
                    b.get(&addr).cloned(),
                    None,
                );
                n += 1;
            }
        }
    }
    Ok(n)
}
pub fn resolve(v: &mut Vault, id: &str, take_incoming: bool) -> R<()> {
    let r = reduce(&v.ops);
    let c = r.conflicts.get(id).ok_or("Конфликт не найден")?;
    if !writable(&v.role, &c.address.scope) {
        return Err("Нет права изменения плана".into());
    }
    let now = r.rows.get(&c.address).cloned();
    let chosen = if take_incoming {
        c.incoming.clone()
    } else {
        now.clone()
    };
    append(v, c.address.clone(), now, chosen, Some(id.into()));
    Ok(())
}
pub fn validate_op(op: &Op, scope: &Scope) -> R<()> {
    if &op.address.scope != scope
        || !allowed(&op.address)
        || Uuid::parse_str(&op.id).is_err()
        || Uuid::parse_str(&op.actor).is_err()
        || op.seq == 0
        || op.seq == u64::MAX
    {
        return Err("Некорректная операция".into());
    }
    if op.address.section == "goals" {
        for val in [&op.before, &op.after].into_iter().flatten() {
            if (val["isSecret"].as_bool() == Some(true)) != (*scope == Scope::Private)
                || id(val)? != op.address.id
            {
                return Err("Личные цели не могут попадать в общий план".into());
            }
        }
    }
    Ok(())
}
pub fn merge(v: &mut Vault, incoming: Vec<Op>) -> R<usize> {
    let mut known: BTreeMap<String, Op> =
        v.ops.iter().map(|op| (op.id.clone(), op.clone())).collect();
    let mut n = 0;
    for op in incoming {
        validate_op(&op, &op.address.scope)?;
        if let Some(existing) = known.get(&op.id) {
            if existing != &op {
                return Err("Повтор ID с другими данными".into());
            }
        } else {
            known.insert(op.id.clone(), op.clone());
            v.ops.push(op);
            n += 1
        }
    }
    Ok(n)
}
pub fn migrate(v: &mut Vault, items: Vec<(String, Value)>) -> R<Value> {
    if v.role != Role::Owner {
        return Err("Импорт старой базы выполняет владелец".into());
    }
    let mut added = 0;
    let mut unchanged = 0;
    let mut conflicts = 0;
    for (month, mut state) in items {
        if let Some(wants) = state["wants"].as_array_mut() {
            for want in wants {
                if want["author"] == "timur" {
                    want["author"] = json!("owner");
                } else if want["author"] == "lera" {
                    want["author"] = json!("partner");
                }
            }
        }
        use sha2::{Digest, Sha256};
        let marker = B64.encode(Sha256::digest(
            serde_json::to_vec(&json!([month, state])).map_err(err)?,
        ));
        let incoming = flatten(&month, &state, &Role::Owner)?;
        if v.import_ids.contains(&marker) {
            unchanged += incoming.len();
            continue;
        }
        v.import_ids.insert(marker);
        let r = reduce(&v.ops);
        for (address, value) in incoming {
            if let Some(previous) = r.rows.get(&address) {
                if previous == &value {
                    unchanged += 1
                } else {
                    append(v, address, None, Some(value), None);
                    conflicts += 1
                }
            } else if v
                .ops
                .iter()
                .any(|o| o.address == address && o.after.is_none())
            {
                append(v, address, Some(value.clone()), Some(value), None);
                conflicts += 1
            } else {
                append(v, address, None, Some(value), None);
                added += 1
            }
        }
    }
    Ok(json!({"added":added,"unchanged":unchanged,"conflicts":conflicts}))
}
pub fn read_legacy(bytes: &[u8]) -> R<Vec<(String, Value)>> {
    if bytes.len() > 25 * 1024 * 1024 || !bytes.starts_with(b"SQLite format 3\0") {
        return Err("Неверная или слишком большая SQLite база".into());
    }
    let mut c = Connection::open_in_memory().map_err(err)?;
    unsafe {
        let p = rusqlite::ffi::sqlite3_malloc64(bytes.len() as u64) as *mut u8;
        let ptr = std::ptr::NonNull::new(p).ok_or("Недостаточно памяти")?;
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
        let data = rusqlite::serialize::OwnedData::from_raw_nonnull(ptr, bytes.len());
        c.deserialize("main", data, true).map_err(err)?;
    }
    c.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA query_only=ON;")
        .map_err(err)?;
    let mut stmt = c
        .prepare("SELECT month,state FROM monthly_plans ORDER BY month")
        .map_err(err)?;
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .map_err(err)?;
    let mut out = Vec::new();
    for row in rows {
        let (m, s) = row.map_err(err)?;
        let val = serde_json::from_str(&s).map_err(err)?;
        if !month_ok(&m) {
            return Err("Неверный месяц".into());
        }
        if out.len() > 1500 {
            return Err("Слишком много месяцев".into());
        }
        out.push((m, val));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn v(role: Role) -> Vault {
        Vault::fresh("Synthetic User".into(), role)
    }
    fn item(id: &str, x: i64) -> Value {
        json!({"id":id,"name":"Synthetic item","amount":x,"done":true})
    }
    #[test]
    fn encryption_backup_recovery() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("v.db");
        let (mut s, recovery) =
            setup(&p, "Synthetic".into(), Role::Owner, "test-password-123").unwrap();
        assert!(unlock(&p, "wrong").is_err());
        let mut n = empty();
        n["groceries"] = json!([item("a", 5)]);
        save(&mut s.vault, "2026-01", &empty(), &n).unwrap();
        s.persist(&p).unwrap();
        let raw = std::fs::read(&p).unwrap();
        assert!(!String::from_utf8_lossy(&raw).contains("Synthetic item"));
        let s2 = unlock(&p, "test-password-123").unwrap();
        assert_eq!(
            get(&s2.vault, "2026-01").unwrap()["groceries"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        let backup = export_encrypted(&p).unwrap();
        let restored =
            restore_encrypted(&d.path().join("new.db"), &backup, "test-password-123").unwrap();
        assert_ne!(restored.vault.actor, s2.vault.actor);
        assert_eq!(
            get(&restored.vault, "2026-01").unwrap(),
            get(&s2.vault, "2026-01").unwrap()
        );
        let recovered = recover(&p, &recovery, "new-password-123").unwrap();
        assert_eq!(recovered.vault.ops, s2.vault.ops);
        assert!(unlock(&p, "test-password-123").is_err());
        assert!(unlock(&p, "new-password-123").is_ok());
    }
    #[test]
    fn concurrent_merge_parallel_and_conflict() {
        let mut a = v(Role::Owner);
        let mut init = empty();
        init["groceries"] = json!([item("x", 5)]);
        save(&mut a, "2026-01", &empty(), &init).unwrap();
        let mut b = v(Role::Partner);
        merge(&mut b, a.ops.clone()).unwrap();
        let ga = get(&a, "2026-01").unwrap();
        let gb = get(&b, "2026-01").unwrap();
        let (mut ea, mut eb) = (ga.clone(), gb.clone());
        ea["groceries"] = json!([item("x", 10), item("a", 20)]);
        eb["groceries"] = json!([item("x", 15), item("b", 30)]);
        save(&mut a, "2026-01", &ga, &ea).unwrap();
        save(&mut b, "2026-01", &gb, &eb).unwrap();
        let aops = a.ops.clone();
        let bops = b.ops.clone();
        merge(&mut a, bops.clone()).unwrap();
        merge(&mut b, aops.clone()).unwrap();
        assert_eq!(
            get(&a, "2026-01").unwrap()["groceries"],
            get(&b, "2026-01").unwrap()["groceries"]
        );
        assert_eq!(
            get(&a, "2026-01").unwrap()["groceries"]
                .as_array()
                .unwrap()
                .len(),
            3
        );
        assert_eq!(reduce(&a.ops).conflicts.len(), 1);
        let c = reduce(&a.ops).conflicts.keys().next().unwrap().clone();
        resolve(&mut a, &c, true).unwrap();
        assert!(reduce(&a.ops).conflicts.is_empty());
        merge(&mut b, a.ops.clone()).unwrap();
        assert!(reduce(&b.ops).conflicts.is_empty());
        let count = b.ops.len();
        merge(&mut b, a.ops.clone()).unwrap();
        assert_eq!(count, b.ops.len());
    }
    #[test]
    fn role_private_and_budget_reserve() {
        let mut a = v(Role::Owner);
        let mut n = empty();
        n["goals"] = json!([{"id":"p","name":"Synthetic secret","target":120,"months":12,"saved":0,"isSecret":true},{"id":"g","name":"Public goal","target":120,"months":12,"saved":0,"isSecret":false}]);
        n["incomes"]["tAdv"] = json!(500);
        save(&mut a, "2026-01", &empty(), &n).unwrap();
        let mut b = v(Role::Partner);
        let public: Vec<_> = a
            .ops
            .iter()
            .filter(|o| o.address.scope != Scope::Private)
            .cloned()
            .collect();
        assert!(!serde_json::to_string(&public)
            .unwrap()
            .contains("Synthetic secret"));
        merge(&mut b, public).unwrap();
        let old = get(&b, "2026-01").unwrap();
        let mut next = old.clone();
        next["incomes"]["tAdv"] = json!(999);
        save(&mut b, "2026-01", &old, &next).unwrap();
        assert_eq!(get(&b, "2026-01").unwrap()["incomes"]["tAdv"], 500);
        assert!(old["goals"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["id"] == "__reserve" && i["target"] == 10.0));
        assert!(!old.to_string().contains("Synthetic secret"));
    }
    #[test]
    fn import_is_idempotent_and_preserves_edits() {
        let mut a = v(Role::Owner);
        let mut n = empty();
        n["groceries"] = json!([item("x", 5)]);
        let r = migrate(&mut a, vec![("2026-01".into(), n.clone())]).unwrap();
        assert!(r["added"].as_u64().unwrap() > 0);
        let before = get(&a, "2026-01").unwrap();
        let mut edit = before.clone();
        edit["groceries"] = json!([]);
        save(&mut a, "2026-01", &before, &edit).unwrap();
        let count = a.ops.len();
        migrate(&mut a, vec![("2026-01".into(), n.clone())]).unwrap();
        assert_eq!(count, a.ops.len());
        assert!(get(&a, "2026-01").unwrap()["groceries"]
            .as_array()
            .unwrap()
            .is_empty());
        let mut other = n.clone();
        other["groceries"] = json!([item("x", 9)]);
        migrate(&mut a, vec![("2026-01".into(), other)]).unwrap();
        assert_eq!(reduce(&a.ops).conflicts.len(), 1);
        assert!(get(&a, "2026-01").unwrap()["groceries"]
            .as_array()
            .unwrap()
            .is_empty());
    }
    #[test]
    fn legacy_sqlite_read() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("fixture.db");
        let c = Connection::open(&path).unwrap();
        c.execute("CREATE TABLE monthly_plans(month TEXT,state TEXT)", [])
            .unwrap();
        c.execute(
            "INSERT INTO monthly_plans VALUES(?1,?2)",
            ["2026-01", &empty().to_string()],
        )
        .unwrap();
        drop(c);
        let bytes = std::fs::read(path).unwrap();
        let r = read_legacy(&bytes).unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].1, empty());
    }
}
