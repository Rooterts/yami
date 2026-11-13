// Магазин yami: модули, модули бара и виджеты из скриптов, темы и шаблоны других людей. Каталог —
// отдельный репозиторий github.com/Trendorin/yami-store: люди присылают туда свои работы
// (pull request), владелец проверяет и подписывает index.json своим ключом выпусков (ssh, пространство
// yami-store). Шелл верит только подписанному каталогу: подпись проверяется ключами, вшитыми в этот
// бинарь (keys/allowed_signers), каждый файл — по sha256 из каталога и берётся с того коммита, по
// которому каталог собран. Темы и шаблоны ничего не запускают; скрипты и модули — программы, это
// видно на их карточке. Что поставлено и откуда — ~/.local/state/yami/store.json.
// i18n: inline pairs

use crate::app::{App, Msg};
use crate::gfx::Img;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const BASE: &str = "https://raw.githubusercontent.com/Trendorin/yami-store";
/// где каталог принимает работы
pub const REPO: &str = "https://github.com/Trendorin/yami-store";
/// каталог не больше, файл не больше
const MAX_INDEX: u64 = 4 << 20;
const MAX_FILE: u64 = 64 << 20;
/// свежий каталог не перекачивается чаще
const FRESH: Duration = Duration::from_secs(3600);

pub const KINDS: &[(&str, &str)] = &[("", "всё"), ("module", "модули"), ("script", "бар и виджеты"), ("theme", "темы"), ("template", "шаблоны")];

/// текст на нескольких языках: по коду языка, нет — английский
pub type Tr = BTreeMap<String, String>;

pub fn pick(t: &Tr) -> &str {
    let code = yami_px::i18n::code();
    let short = code.split('-').next().unwrap_or(code);
    t.get(code).or_else(|| t.get(short)).or_else(|| t.get("en")).or_else(|| t.values().next()).map(String::as_str).unwrap_or("")
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(default)]
pub struct FileRef {
    pub path: String,
    pub sha256: String,
    pub size: u64,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(default)]
pub struct ScriptSpec {
    /// где он полезен: bar, widget, both
    pub place: String,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(default)]
pub struct TplSpec {
    /// строка, которую нужно добавить в конфиг программы
    pub needs: String,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(default)]
pub struct ModSpec {
    /// модуль yami: ставится установщиком как часть (install.sh --apply)
    pub component: String,
    /// чужой модуль: исходники с этого коммита, бинарь и его `install --yes`
    pub repo: String,
    pub commit: String,
    pub bin: String,
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Item {
    pub id: String,
    pub kind: String,
    pub name: Tr,
    pub summary: Tr,
    pub description: Tr,
    pub author: String,
    pub version: String,
    pub license: String,
    pub homepage: String,
    pub tags: Vec<String>,
    pub official: bool,
    pub requires: String,
    pub preview: Option<FileRef>,
    pub files: Vec<FileRef>,
    pub script: Option<ScriptSpec>,
    pub template: Option<TplSpec>,
    pub module: Option<ModSpec>,
}

impl Item {
    /// запускает ли это что-то на компьютере (скрипт, программа)
    pub fn runs(&self) -> bool {
        matches!(self.kind.as_str(), "script" | "module")
    }

    pub fn size(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }
}

#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Index {
    pub v: u32,
    pub generated: String,
    pub commit: String,
    pub items: Vec<Item>,
}

/// что поставлено из магазина
#[derive(Deserialize, Serialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Got {
    pub version: String,
    pub kind: String,
    /// файлы, что положили (и их sha256: изменённое руками при удалении остаётся)
    pub files: BTreeMap<String, String>,
    /// тема: имя в библиотеке; скрипт: имя модуля; модуль: часть установщика или бинарь
    pub name: String,
    pub at: i64,
}

pub type Installed = BTreeMap<String, Got>;

fn state_file() -> PathBuf {
    crate::config::state_dir().join("store.json")
}

pub fn installed() -> Installed {
    std::fs::read_to_string(state_file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn save_installed(i: &Installed) {
    let _ = crate::config::write_atomic(&state_file(), &(serde_json::to_string_pretty(i).unwrap_or_default() + "\n"));
}

fn cache() -> PathBuf {
    yami_px::paths::cache_dir().join("yami/store")
}

#[derive(Clone, Debug, PartialEq)]
pub enum Load {
    Idle,
    Busy,
    Ok,
    Err(String),
}

/// магазин в состоянии шелла
pub struct Store {
    pub index: Option<Index>,
    pub load: Load,
    /// кто подписал каталог
    pub signer: String,
    pub at: Option<Instant>,
    pub got: Installed,
    /// фильтр по виду и страница: all, installed, updates
    pub kind: &'static str,
    pub page: &'static str,
    pub q: crate::ui::Field,
    /// открытая карточка
    pub open: Option<String>,
    /// что ставится сейчас: id и последняя строка хода
    pub busy: Option<(String, String)>,
    /// итог последнего действия: текст и ошибка ли
    pub msg: Option<(String, bool)>,
    pub thumbs: HashMap<String, Option<Img>>,
    pub thumbs_asked: bool,
}

impl Default for Store {
    fn default() -> Store {
        Store { index: None, load: Load::Idle, signer: String::new(), at: None, got: Installed::new(), kind: "", page: "all", q: Default::default(), open: None, busy: None, msg: None, thumbs: HashMap::new(), thumbs_asked: false }
    }
}

impl Store {
    pub fn item(&self, id: &str) -> Option<&Item> {
        self.index.as_ref()?.items.iter().find(|i| i.id == id)
    }

    /// есть ли обновление: поставлено, а в каталоге версия другая
    pub fn update(&self, i: &Item) -> bool {
        self.got.get(&i.id).is_some_and(|g| g.version != i.version)
    }

    /// что показать: фильтр, страница, поиск; официальные сначала, потом по имени
    pub fn shown(&self) -> Vec<&Item> {
        let Some(ix) = &self.index else { return vec![] };
        let q = self.q.text.trim().to_lowercase();
        let mut v: Vec<&Item> = ix
            .items
            .iter()
            .filter(|i| self.kind.is_empty() || i.kind == self.kind)
            .filter(|i| match self.page {
                "installed" => self.got.contains_key(&i.id),
                "updates" => self.update(i),
                _ => true,
            })
            .filter(|i| q.is_empty() || [pick(&i.name), pick(&i.summary), &i.author, &i.id].iter().any(|s| s.to_lowercase().contains(&q)) || i.tags.iter().any(|t| t.to_lowercase().contains(&q)))
            .collect();
        v.sort_by(|a, b| b.official.cmp(&a.official).then_with(|| pick(&a.name).to_lowercase().cmp(&pick(&b.name).to_lowercase())));
        v
    }

    pub fn updates(&self) -> usize {
        self.index.as_ref().map(|ix| ix.items.iter().filter(|i| self.update(i)).count()).unwrap_or(0)
    }
}

/// откуда каталог: YAMI_STORE — своя папка (проверка работ перед pull request), иначе GitHub
fn local() -> Option<PathBuf> {
    std::env::var_os("YAMI_STORE").map(PathBuf::from).filter(|p| p.join("index.json").is_file())
}

/// скачать путь каталога (или взять из своей папки) в файл; https, предел размера
fn get(path: &str, commit: &str, to: &Path, max: u64) -> Result<(), String> {
    if path.contains("..") || path.starts_with('/') {
        return Err("bad path".into());
    }
    if let Some(d) = local() {
        return std::fs::copy(d.join(path), to).map(|_| ()).map_err(|e| format!("{path}: {e}"));
    }
    let url = format!("{BASE}/{commit}/{path}");
    let ok = crate::proc::curl(60, max).args(["-fL", "-o"]).arg(to).arg("--").arg(&url).status().map(|s| s.success()).unwrap_or(false);
    if ok {
        Ok(())
    } else {
        Err(crate::tf!("не скачалось: {}", "download failed: {}", "falha no download: {}", path))
    }
}

/// подпись каталога: ssh-keygen -Y verify ключами, вшитыми в шелл (пространство yami-store)
fn verify(data: &Path, sig: &Path) -> Result<String, String> {
    if local().is_some() && std::env::var_os("YAMI_STORE_UNSIGNED").is_some() {
        return Ok("local".into());
    }
    verify_with(crate::update::built_keys(), data, sig, &crate::config::state_dir().join("store-keys"))
}

/// подпись ключами keys (формат allowed_signers); kf — куда положить их для ssh-keygen
fn verify_with(keys: &str, data: &Path, sig: &Path, kf: &Path) -> Result<String, String> {
    let principals: Vec<&str> = keys.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).filter_map(|l| l.split_whitespace().next()).collect();
    if principals.is_empty() {
        return Err(crate::tf!("в этой сборке нет ключей подписи", "this build has no signing keys", "esta compilação não tem chaves de assinatura"));
    }
    crate::config::write_atomic(kf, &(keys.to_string() + "\n")).map_err(|e| e.to_string())?;
    for p in principals {
        let Ok(input) = std::fs::File::open(data) else { break };
        let ok = Command::new("ssh-keygen").args(["-Y", "verify", "-n", "yami-store", "-I", p, "-f"]).arg(kf).arg("-s").arg(sig).stdin(input).stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false);
        if ok {
            return Ok(p.to_string());
        }
    }
    Err(crate::tf!("подпись каталога не сходится: магазин закрыт", "the catalogue's signature does not check out: the store stays closed", "a assinatura do catálogo não confere: a loja continua fechada"))
}

pub fn sha256_file(p: &Path) -> Option<String> {
    let o = Command::new("sha256sum").arg("--").arg(p).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    let s = String::from_utf8_lossy(&o.stdout);
    let h = s.split_whitespace().next()?;
    (h.len() == 64 && h.bytes().all(|c| c.is_ascii_hexdigit())).then(|| h.to_lowercase())
}

/// каталог: свежий кеш или скачать с подписью; проверить и разобрать
pub fn fetch(force: bool) -> Result<(Index, String), String> {
    let dir = cache();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let (ix, sig) = (dir.join("index.json"), dir.join("index.json.sig"));
    let fresh = !force && local().is_none() && std::fs::metadata(&ix).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|e| e < FRESH) && sig.exists();
    if !fresh {
        let (tix, tsig) = (dir.join("index.json.new"), dir.join("index.json.sig.new"));
        if let Some(d) = local() {
            std::fs::copy(d.join("index.json"), &tix).map_err(|e| e.to_string())?;
            let _ = std::fs::copy(d.join("index.json.sig"), &tsig);
        } else {
            for (name, to, max) in [("index.json", &tix, MAX_INDEX), ("index.json.sig", &tsig, 64 << 10)] {
                let url = format!("{BASE}/main/{name}");
                let ok = crate::proc::curl(30, max).args(["-fL", "-o"]).arg(to).arg("--").arg(&url).status().map(|s| s.success()).unwrap_or(false);
                if !ok {
                    // нет сети — старый подписанный каталог лучше, чем ничего
                    if ix.exists() && sig.exists() {
                        break;
                    }
                    return Err(crate::tf!("каталог не скачался: нет сети?", "the catalogue did not download: no network?", "o catálogo não baixou: sem rede?"));
                }
            }
        }
        if tix.exists() && tsig.exists() {
            let who = verify(&tix, &tsig)?;
            let _ = std::fs::rename(&tix, &ix);
            let _ = std::fs::rename(&tsig, &sig);
            let ixv: Index = serde_json::from_slice(&std::fs::read(&ix).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
            return Ok((ixv, who));
        }
        if local().is_some() {
            let who = verify(&tix, &tsig)?;
            let ixv: Index = serde_json::from_slice(&std::fs::read(&tix).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
            return Ok((ixv, who));
        }
    }
    let who = verify(&ix, &sig)?;
    let ixv: Index = serde_json::from_slice(&std::fs::read(&ix).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    if ixv.v != 1 {
        return Err(crate::tf!("каталог новее этой версии yami: обнови yami", "the catalogue is newer than this yami: update yami", "o catálogo é mais novo que este yami: atualize o yami"));
    }
    Ok((ixv, who))
}

/// файл каталога в кеш (по sha256: одинаковый не качается дважды), проверка суммы
fn cached(f: &FileRef, commit: &str) -> Result<PathBuf, String> {
    let h = f.sha256.to_lowercase();
    if h.len() != 64 || !h.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("bad sha256".into());
    }
    let dir = cache().join("files");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let p = dir.join(&h);
    if sha256_file(&p).as_deref() == Some(&h) {
        return Ok(p);
    }
    let tmp = dir.join(format!("{h}.part"));
    get(&f.path, commit, &tmp, MAX_FILE.min(f.size.max(1) + 1024))?;
    if sha256_file(&tmp).as_deref() != Some(&h) {
        let _ = std::fs::remove_file(&tmp);
        return Err(crate::tf!("{}: сумма не сходится, файл подменён или испорчен", "{}: the checksum does not match, the file was swapped or damaged", "{}: a soma não confere, o arquivo foi trocado ou danificado", f.path));
    }
    std::fs::rename(&tmp, &p).map_err(|e| e.to_string())?;
    Ok(p)
}

fn safe_name(s: &str) -> Option<String> {
    let n: String = s.chars().filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')).collect();
    (!n.is_empty() && !n.starts_with('.') && n.len() <= 64).then_some(n)
}

/// поставить работу (в нити шелла или из терминала); step — строки хода. Ответ — что вышло
pub fn install(it: &Item, commit: &str, step: &dyn Fn(String)) -> Result<Got, String> {
    let now = crate::clock::unix_now() as i64;
    let mut got = Got { version: it.version.clone(), kind: it.kind.clone(), files: BTreeMap::new(), name: String::new(), at: now };
    let before = installed();
    let ours = |p: &Path| before.get(&it.id).is_some_and(|g| g.files.contains_key(&p.display().to_string()));
    match it.kind.as_str() {
        "theme" => {
            let f = it.files.first().ok_or("no file")?;
            step(crate::tf!("скачиваю {}", "downloading {}", "baixando {}", f.path));
            let p = cached(f, commit)?;
            let name = crate::bundle::add_theme(&p, &it.id)?;
            got.name = name.clone();
            if let Some(tp) = crate::bundle::theme_file(&name) {
                got.files.insert(tp.display().to_string(), sha256_file(&tp).unwrap_or_default());
            }
        }
        "script" => {
            let f = it.files.first().ok_or("no file")?;
            let name = safe_name(&it.id).ok_or("bad id")?;
            let to = crate::config::config_dir().join("yami/scripts").join(&name);
            if to.exists() && !ours(&to) {
                return Err(crate::tf!("скрипт {} уже есть и он не из магазина: переименуй свой", "a script named {} exists and is not from the store: rename yours", "já existe um script {} que não é da loja: renomeie o seu", name));
            }
            step(crate::tf!("скачиваю {}", "downloading {}", "baixando {}", f.path));
            let p = cached(f, commit)?;
            std::fs::create_dir_all(to.parent().unwrap_or(&to)).map_err(|e| e.to_string())?;
            std::fs::copy(&p, &to).map_err(|e| e.to_string())?;
            let _ = std::fs::set_permissions(&to, std::os::unix::fs::PermissionsExt::from_mode(0o755));
            got.name = format!("x:{name}");
            got.files.insert(to.display().to_string(), f.sha256.to_lowercase());
        }
        "template" => {
            let dir = crate::config::config_dir().join("yami/templates");
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            for f in &it.files {
                let base = Path::new(&f.path).file_name().and_then(|n| n.to_str()).and_then(safe_name).ok_or("bad file name")?;
                let to = dir.join(&base);
                if to.exists() && !ours(&to) && sha256_file(&to).as_deref() != Some(&f.sha256.to_lowercase()) {
                    return Err(crate::tf!("шаблон {} уже есть: свой не перезаписываю", "a template named {} exists: yours is not overwritten", "já existe um modelo {}: o seu não é sobrescrito", base));
                }
                step(crate::tf!("скачиваю {}", "downloading {}", "baixando {}", f.path));
                let p = cached(f, commit)?;
                std::fs::copy(&p, &to).map_err(|e| e.to_string())?;
                got.files.insert(to.display().to_string(), f.sha256.to_lowercase());
            }
            got.name = it.id.clone();
        }
        "module" => {
            let m = it.module.as_ref().ok_or("no module")?;
            if !m.component.is_empty() {
                return Err("component".into());
            }
            got.name = build_module(it, m, step)?;
        }
        k => return Err(crate::tf!("неизвестный вид: {}", "unknown kind: {}", "tipo desconhecido: {}", k)),
    }
    let mut all = installed();
    all.insert(it.id.clone(), got.clone());
    save_installed(&all);
    Ok(got)
}

/// чужой модуль: исходники с коммита из каталога, сборка, `БИНАРЬ install --yes`
fn build_module(it: &Item, m: &ModSpec, step: &dyn Fn(String)) -> Result<String, String> {
    let commit = m.commit.to_lowercase();
    if !m.repo.starts_with("https://") || commit.len() != 40 || !commit.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("bad module source".into());
    }
    let bin = safe_name(&m.bin).ok_or("bad bin")?;
    if !crate::proc::have("cargo") {
        return Err(crate::tf!("нужен Rust (cargo): модуль собирается из исходников", "Rust (cargo) is needed: the module builds from source", "é preciso o Rust (cargo): o módulo é compilado do código-fonte"));
    }
    let src = cache().join("src").join(safe_name(&it.id).ok_or("bad id")?);
    let run = |c: &mut Command| -> Result<(), String> {
        let o = c.stdin(Stdio::null()).output().map_err(|e| e.to_string())?;
        if o.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&o.stderr).lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("failed").to_string())
        }
    };
    step(crate::tf!("исходники {}", "sources of {}", "código-fonte de {}", m.repo));
    if !src.join(".git").exists() {
        let _ = std::fs::remove_dir_all(&src);
        std::fs::create_dir_all(&src).map_err(|e| e.to_string())?;
        run(Command::new("git").arg("-C").arg(&src).args(["init", "-q"]))?;
    }
    run(Command::new("git").arg("-C").arg(&src).args(["fetch", "-q", "--depth", "1", &m.repo, &commit]))?;
    run(Command::new("git").arg("-C").arg(&src).args(["-c", "advice.detachedHead=false", "checkout", "-q", "--force", "--detach", "FETCH_HEAD"]))?;
    let head = Command::new("git").arg("-C").arg(&src).args(["rev-parse", "HEAD"]).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    if head != commit {
        return Err(crate::tf!("коммит не тот, что в каталоге", "not the commit the catalogue names", "não é o commit do catálogo"));
    }
    step(crate::tf!("собираю {} (несколько минут)", "building {} (a few minutes)", "compilando {} (alguns minutos)", bin));
    run(Command::new("nice").args(["-n", "10", "cargo", "build", "--release", "--locked", "--quiet"]).current_dir(&src))?;
    let exe = src.join("target/release").join(&bin);
    if !exe.is_file() {
        return Err(crate::tf!("сборка не дала {}", "the build did not produce {}", "a compilação não gerou {}", bin));
    }
    step(crate::tf!("ставлю {}", "installing {}", "instalando {}", bin));
    run(Command::new(&exe).args(["install", "--yes"]))?;
    Ok(bin)
}

/// убрать поставленное; изменённое руками остаётся (сказать об этом)
pub fn remove(id: &str) -> Result<String, String> {
    let mut all = installed();
    let Some(g) = all.get(id).cloned() else { return Err(crate::tf!("{} не из магазина", "{} is not from the store", "{} não é da loja", id)) };
    let mut kept = vec![];
    match g.kind.as_str() {
        "module" => {
            if !g.name.is_empty() && crate::proc::have(&g.name) {
                let ok = Command::new(&g.name).args(["uninstall", "--yes"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().map(|s| s.success()).unwrap_or(false);
                if !ok {
                    return Err(crate::tf!("{} uninstall не вышел", "{} uninstall failed", "{} uninstall falhou", g.name));
                }
            }
        }
        _ => {
            for (p, sum) in &g.files {
                let p = Path::new(p);
                if !p.exists() {
                    continue;
                }
                if sha256_file(p).as_deref() == Some(sum.as_str()) || g.kind == "theme" {
                    let _ = std::fs::remove_file(p);
                } else {
                    kept.push(p.display().to_string());
                }
            }
        }
    }
    all.remove(id);
    save_installed(&all);
    Ok(if kept.is_empty() { String::new() } else { crate::tf!("изменённое тобой оставлено: {}", "what you changed stays: {}", "o que você alterou ficou: {}", kept.join(", ")) })
}

/// превью для карточки: из кеша по sha256, ужато до w×h
fn preview(f: &FileRef, commit: &str, w: u32, h: u32) -> Option<Img> {
    let p = cached(f, commit).ok()?;
    let data = yami_px::paths::read_capped(&p, 8 << 20)?;
    let img = yami_px::icons::decode(&data, 64 << 20)?.to_rgba8();
    let small = image::imageops::resize(&img, w, h, image::imageops::FilterType::Triangle);
    Some(yami_px::icons::from_rgba(&small))
}

/// размер превью: во всю ширину страницы работы (в карточке оно ужимается)
pub const THUMB: (u32, u32) = (480, 240);

impl App {
    /// вкладка открыта: каталог (кеш или сеть) и что поставлено
    pub fn store_open(&mut self, force: bool) {
        self.st.store.got = installed();
        if self.st.store.load == Load::Busy || (!force && self.st.store.index.is_some() && self.st.store.at.is_some_and(|a| a.elapsed() < FRESH)) {
            return;
        }
        self.st.store.load = Load::Busy;
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Store(fetch(force)));
        });
    }

    pub fn store_got(&mut self, r: Result<(Index, String), String>) {
        let s = &mut self.st.store;
        match r {
            Ok((ix, who)) => {
                s.index = Some(ix);
                s.signer = who;
                s.load = Load::Ok;
                s.at = Some(Instant::now());
                s.thumbs.clear();
                s.thumbs_asked = false;
            }
            Err(e) => s.load = Load::Err(e),
        }
        self.store_thumbs();
        self.dirty(&crate::app::SKind::Modal);
    }

    /// превью карточек — одна нить на все, по очереди
    pub fn store_thumbs(&mut self) {
        let s = &mut self.st.store;
        if s.thumbs_asked {
            return;
        }
        let Some(ix) = s.index.clone() else { return };
        s.thumbs_asked = true;
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            for it in &ix.items {
                let img = it.preview.as_ref().and_then(|f| preview(f, &ix.commit, THUMB.0, THUMB.1));
                if tx.send(Msg::StoreThumb(it.id.clone(), img)).is_err() {
                    return;
                }
            }
        });
    }

    /// настройки закрыты: картинки отпустить
    pub fn store_free(&mut self) {
        self.st.store.thumbs.clear();
        self.st.store.thumbs_asked = false;
    }

    pub fn store_install(&mut self, id: &str) {
        let Some(it) = self.st.store.item(id).cloned() else { return };
        if self.st.store.busy.is_some() {
            return;
        }
        // модуль yami — через первую настройку: там выбор частей, пароль sudo и ход установки
        if let Some(comp) = it.module.as_ref().map(|m| m.component.clone()).filter(|c| !c.is_empty()) {
            self.welcome_open("modules");
            if let Some(w) = self.st.welcome.as_mut() {
                for m in w.mods.iter_mut().filter(|m| m.id == comp) {
                    m.want = true;
                }
            }
            return;
        }
        let commit = self.st.store.index.as_ref().map(|i| i.commit.clone()).unwrap_or_default();
        self.st.store.busy = Some((id.to_string(), String::new()));
        self.st.store.msg = None;
        let tx = self.tx.clone();
        let id = id.to_string();
        std::thread::spawn(move || {
            let tx2 = tx.clone();
            let id2 = id.clone();
            let step = move |s: String| {
                let _ = tx2.send(Msg::StoreStep(id2.clone(), s));
            };
            let r = install(&it, &commit, &step);
            let _ = tx.send(Msg::StoreDone(id, r.map(|g| g.name)));
        });
        self.dirty(&crate::app::SKind::Modal);
    }

    pub fn store_done(&mut self, id: String, r: Result<String, String>) {
        let name = self.st.store.item(&id).map(|i| pick(&i.name).to_string()).unwrap_or(id.clone());
        self.st.store.busy = None;
        self.st.store.got = installed();
        self.st.store.msg = Some(match r {
            Ok(_) => (crate::tf!("{}: поставлено", "{}: installed", "{}: instalado", name), false),
            Err(e) => (crate::tf!("{}: не вышло — {}", "{}: failed: {}", "{}: falhou: {}", name, e), true),
        });
        // темы — в библиотеку (её список читается заново), шаблоны применит слежение за папкой шаблонов
        self.theme_do("list", 0);
        self.dirty(&crate::app::SKind::Modal);
    }

    pub fn store_remove(&mut self, id: &str) {
        let name = self.st.store.item(id).map(|i| pick(&i.name).to_string()).unwrap_or(id.to_string());
        let comp = self.st.store.item(id).and_then(|i| i.module.as_ref()).map(|m| m.component.clone()).filter(|c| !c.is_empty());
        if comp.is_some() {
            // модуль yami убирается там же, где ставится
            self.welcome_open("modules");
            return;
        }
        let r = remove(id);
        // скрипт уходит и из бара
        if let Some(g) = self.st.store.got.get(id).filter(|g| g.kind == "script") {
            let m = g.name.clone();
            for l in [&mut self.st.set.bar_left, &mut self.st.set.bar_center, &mut self.st.set.bar_right] {
                l.retain(|x| *x != m);
            }
            self.settings_changed();
        }
        self.st.store.got = installed();
        self.st.store.msg = Some(match r {
            Ok(note) if note.is_empty() => (crate::tf!("{}: убрано", "{}: removed", "{}: removido", name), false),
            Ok(note) => (note, false),
            Err(e) => (e, true),
        });
        self.theme_do("list", 0);
        self.dirty(&crate::app::SKind::Modal);
    }

    /// скрипт из магазина — в бар (правая группа, перед часами)
    pub fn store_to_bar(&mut self, id: &str) {
        let Some(m) = self.st.store.got.get(id).filter(|g| g.kind == "script").map(|g| g.name.clone()) else { return };
        let s = &mut self.st.set;
        if [&s.bar_left, &s.bar_center, &s.bar_right].iter().any(|l| l.contains(&m)) {
            return;
        }
        let at = s.bar_right.iter().position(|x| x == "clock").unwrap_or(s.bar_right.len());
        s.bar_right.insert(at, m);
        self.settings_changed();
        self.dirty(&crate::app::SKind::Modal);
    }
}

impl App {
    pub fn store_click(&mut self, a: crate::ui::Act) {
        use crate::ui::Act;
        let s = &mut self.st.store;
        match a {
            Act::StoreOpen(id) => {
                s.open = Some(id);
                s.msg = None;
                self.st.sscroll = (0, "store");
            }
            Act::StoreBack => {
                s.open = None;
                s.msg = None;
            }
            Act::StoreKind(k) => s.kind = k,
            Act::StorePage(p) => s.page = p,
            Act::StoreInstall(id) => return self.store_install(&id),
            Act::StoreRemove(id) => return self.store_remove(&id),
            Act::StoreBar(id) => return self.store_to_bar(&id),
            Act::StoreApply(id) => {
                let Some(name) = s.got.get(&id).map(|g| g.name.clone()) else { return };
                self.save_now();
                let tx = self.tx.clone();
                std::thread::spawn(move || {
                    let r = crate::bundle::apply(&name).map(|_| crate::tf!("применена: {}", "applied: {}", "aplicado: {}", name));
                    let _ = tx.send(Msg::Themes(crate::bundle::cards(), r.unwrap_or_else(|e| e), true));
                    yami_px::trim_heap();
                });
                return;
            }
            Act::StoreRefresh => return self.store_open(true),
            Act::StoreLink(url) => {
                if url.starts_with("https://") {
                    App::spawn(&["xdg-open".to_string(), url]);
                }
                return;
            }
            _ => return,
        }
        self.dirty(&crate::app::SKind::Modal);
    }
}

/// `yami store [list|info ID|install ID|remove ID|update|refresh]`
pub fn cli(y: &crate::cmd::Sty, args: &[&str]) -> i32 {
    let force = matches!(args.first(), Some(&"refresh"));
    let (ix, who) = match fetch(force) {
        Ok(x) => x,
        Err(e) => {
            eprintln!(" {} {e}", y.bad("✕"));
            return 1;
        }
    };
    let got = installed();
    let find = |id: &str| ix.items.iter().find(|i| i.id == id);
    let line = |i: &Item| {
        let mark = match got.get(&i.id) {
            Some(g) if g.version != i.version => y.warn("↑"),
            Some(_) => y.ok("✓"),
            None => " ".into(),
        };
        let kind = crate::i18n::tr(match i.kind.as_str() {
            "module" => "модуль",
            "script" => "бар и виджеты",
            "theme" => "тема",
            _ => "шаблон",
        });
        println!(" {mark} {:<16} {}  {}", i.id, pick(&i.name), y.dim(&format!("{kind} · {} · {}", i.author, i.version)));
    };
    match args {
        [] | ["list"] | ["refresh"] => {
            y.section(&crate::tf!("магазин · подпись: {}", "store · signed by {}", "loja · assinado por {}", who));
            for i in &ix.items {
                line(i);
            }
            println!("\n   {}", y.dim(&crate::tf!("yami store install ID · ✓ поставлено, ↑ есть обновление · прислать своё: {}", "yami store install ID · ✓ installed, ↑ an update · send your own: {}", "yami store install ID · ✓ instalado, ↑ atualização · envie o seu: {}", REPO)));
            0
        }
        ["info", id] => {
            let Some(i) = find(id) else {
                eprintln!(" {} {}", y.bad("✕"), crate::tf!("нет в каталоге: {}", "not in the catalogue: {}", "não está no catálogo: {}", id));
                return 1;
            };
            line(i);
            println!("\n {}\n", pick(&i.summary));
            for p in pick(&i.description).split('\n').filter(|p| !p.trim().is_empty()) {
                println!(" {p}\n");
            }
            if i.runs() {
                println!(" {}", y.warn(crate::i18n::tr("запускает программу на этом компьютере")));
            }
            if !i.homepage.is_empty() {
                println!(" {}", y.dim(&i.homepage));
            }
            0
        }
        ["install", id] | ["remove", id] => {
            let Some(i) = find(id) else {
                eprintln!(" {} {}", y.bad("✕"), crate::tf!("нет в каталоге: {}", "not in the catalogue: {}", "não está no catálogo: {}", id));
                return 1;
            };
            if i.module.as_ref().is_some_and(|m| !m.component.is_empty()) {
                println!(" {}", crate::tf!("{} — часть yami: поставь или убери её в первой настройке (yami setup modules)", "{} is a part of yami: install or remove it in the first-run setup (yami setup modules)", "{} é uma parte do yami: instale ou remova na configuração inicial (yami setup modules)", pick(&i.name)));
                return 0;
            }
            let r = if args[0] == "install" { install(i, &ix.commit, &|s| println!("   {}", y.dim(&s))).map(|_| String::new()) } else { remove(id) };
            match r {
                Ok(note) => {
                    println!(" {} {}", y.ok("✓"), if args[0] == "install" { crate::tf!("{}: поставлено", "{}: installed", "{}: instalado", pick(&i.name)) } else { crate::tf!("{}: убрано", "{}: removed", "{}: removido", pick(&i.name)) });
                    if !note.is_empty() {
                        println!("   {}", y.dim(&note));
                    }
                    if args[0] == "install" && i.kind == "script" {
                        println!("   {}", y.dim(&crate::tf!("в бар: настройки → бар → добавить x:{}", "to the bar: settings → bar → add x:{}", "na barra: configurações → barra → adicionar x:{}", i.id)));
                    }
                    0
                }
                Err(e) => {
                    eprintln!(" {} {e}", y.bad("✕"));
                    1
                }
            }
        }
        ["update"] => {
            let mut bad = 0;
            for i in ix.items.iter().filter(|i| got.get(&i.id).is_some_and(|g| g.version != i.version) && i.module.as_ref().is_none_or(|m| m.component.is_empty())) {
                match install(i, &ix.commit, &|_| {}) {
                    Ok(_) => println!(" {} {} {}", y.ok("✓"), i.id, i.version),
                    Err(e) => {
                        bad += 1;
                        eprintln!(" {} {}: {e}", y.bad("✕"), i.id);
                    }
                }
            }
            i32::from(bad > 0)
        }
        _ => {
            eprintln!(" {} yami store [list | info ID | install ID | remove ID | update | refresh]", y.bad("✕"));
            2
        }
    }
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    /// подпись настоящим ssh-keygen: своя проходит, чужое пространство и подмена каталога — нет
    #[test]
    fn signed_catalogue() {
        let d = yami_px::paths::private_tmp("yami-store-sig").unwrap();
        let key = d.join("k");
        if !Command::new("ssh-keygen").args(["-q", "-t", "ed25519", "-N", "", "-C", "t", "-f"]).arg(&key).status().is_ok_and(|s| s.success()) {
            return;
        }
        let pubkey = std::fs::read_to_string(d.join("k.pub")).unwrap();
        let pk: Vec<&str> = pubkey.split_whitespace().take(2).collect();
        let keys = format!("me@x namespaces=\"git,yami-release,yami-store\" {} {}", pk[0], pk[1]);
        let data = d.join("index.json");
        std::fs::write(&data, "{\"v\":1}").unwrap();
        let sign = |ns: &str| Command::new("ssh-keygen").args(["-q", "-Y", "sign", "-n", ns, "-f"]).arg(&key).arg(&data).status().unwrap();
        assert!(sign("yami-store").success());
        let (sig, kf) = (d.join("index.json.sig"), d.join("keys"));
        assert_eq!(super::verify_with(&keys, &data, &sig, &kf).as_deref(), Ok("me@x"));
        std::fs::write(&data, "{\"v\":1,\"items\":[]}").unwrap();
        assert!(super::verify_with(&keys, &data, &sig, &kf).is_err());
        std::fs::write(&data, "{\"v\":1}").unwrap();
        std::fs::remove_file(&sig).unwrap();
        assert!(sign("git").success());
        assert!(super::verify_with(&keys, &data, &sig, &kf).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}

/// образец каталога для `shot settings:store` (item — открыта карточка; превью — заглушки по виду)
pub fn mock(st: &mut crate::app::State, item: bool) {
    let tr = |en: &str| -> Tr { [("en".to_string(), en.to_string())].into_iter().collect() };
    let it = |id: &str, kind: &str, name: &str, sum: &str, official: bool| Item {
        id: id.into(),
        kind: kind.into(),
        name: tr(name),
        summary: tr(sum),
        author: if official { "Trendorin".into() } else { "ashwalker".into() },
        version: "1.0.0".into(),
        license: "MIT".into(),
        official,
        files: vec![FileRef { path: format!("items/{id}/files/{id}"), sha256: "0".repeat(64), size: 2048 }],
        ..Default::default()
    };
    let mut phone = it("yami-connect", "module", "Phone (yami-connect)", "Your phone on the desktop: files, notifications, clipboard, music, find it", true);
    phone.description = tr("Install the KDE Connect app on the phone and pair it once: nothing of KDE goes on this computer.\nSend files both ways, reply to the phone's notifications here, the clipboard follows, the phone's music is at hand.");
    phone.tags = vec!["phone".into(), "kde-connect".into()];
    phone.module = Some(ModSpec { component: "connect".into(), ..Default::default() });
    phone.files.clear();
    let items = vec![
        phone,
        it("paper", "theme", "Paper", "A light theme: warm grey paper and a terracotta accent", true),
        it("pomodoro", "script", "Pomodoro", "A focus timer in the bar: click for 25 minutes of work, then 5 of rest", true),
        it("tmux", "template", "tmux", "tmux in your palette: status line, windows, panes, messages", true),
        it("crt-glow", "theme", "CRT glow", "Green phosphor and scanlines, like a terminal from 1984", false),
        it("weather-ticker", "script", "Weather ticker", "The forecast for the next hours, one line in the bar", false),
    ];
    let s = &mut st.store;
    s.index = Some(Index { v: 1, generated: "2026-11-14T10:00:00Z".into(), commit: "8ea9acb43af4".into(), items });
    s.load = Load::Ok;
    s.signer = "193045225+Trendorin@users.noreply.github.com".into();
    s.got = [("paper".to_string(), Got { version: "0.9.0".into(), kind: "theme".into(), ..Default::default() }), ("tmux".to_string(), Got { version: "1.0.0".into(), kind: "template".into(), ..Default::default() })].into_iter().collect();
    s.open = item.then(|| "yami-connect".to_string());
}

/// `shot settings:store` с YAMI_STORE: настоящий каталог из своей папки и его превью (автор видит
/// свою карточку до pull request). Нет папки — false, остаётся образец
pub fn shot_local(st: &mut crate::app::State) -> bool {
    if local().is_none() {
        return false;
    }
    let Ok((ix, who)) = fetch(false) else { return false };
    let s = &mut st.store;
    for it in &ix.items {
        let img = it.preview.as_ref().and_then(|f| preview(f, &ix.commit, THUMB.0, THUMB.1));
        s.thumbs.insert(it.id.clone(), img);
    }
    s.index = Some(ix);
    s.signer = who;
    s.load = Load::Ok;
    s.got = installed();
    true
}
