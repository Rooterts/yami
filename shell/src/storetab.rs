// Настройки → магазин (store.rs): каталог карточками с превью, поиск, фильтр по виду, страницы «всё»,
// «поставлено», «обновления»; карточка работы — описание, кто сделал, лицензия, что она может
// (запускает ли программы), поставить, обновить, убрать, в бар, применить тему.

use crate::app::State;
use crate::font::{PX, PX24};
use crate::gfx::R;
use crate::settings::title;
use crate::store::{pick, Item, Load, KINDS};
use crate::ui::{Act, Cur, Tone, Ui};

fn kind_name(k: &str) -> &'static str {
    match k {
        "module" => "модуль",
        "script" => "бар и виджеты",
        "theme" => "тема",
        "template" => "шаблон",
        _ => "",
    }
}

fn human(n: u64) -> String {
    let f = n as f64;
    if f >= 1e6 {
        format!("{:.1} MB", f / 1e6)
    } else if f >= 1e3 {
        format!("{:.0} KB", f / 1e3)
    } else {
        format!("{n} B")
    }
}

pub fn tab(ui: &mut Ui, st: &State, b: R) {
    let s = &st.store;
    if let Some(it) = s.open.as_ref().and_then(|id| s.item(id)) {
        return details(ui, st, it, b);
    }
    let t = ui.t;
    let mut y = b.y;
    // поиск, обновить, состояние каталога
    let qf = st.field_focus == Some("store_q");
    ui.field(R::new(b.x, y, 260, 26), &s.q, "искать: имя, автор, метка", qf, false, Act::SField("store_q"));
    ui.button(R::new(b.x + 268, y, 34, 26), "", "reboot", Tone::Ghost, false, s.load != Load::Busy, Act::StoreRefresh);
    let (status, col) = match &s.load {
        Load::Busy => (crate::i18n::tr("каталог…").to_string(), t.text_faint),
        Load::Err(e) => (e.clone(), t.warn),
        _ => match &s.index {
            Some(ix) => (crate::tf!("{} работ · подпись: {}", "{} works · signed by {}", "{} trabalhos · assinado por {}", ix.items.len(), short_signer(&s.signer)), t.text_faint),
            None => (String::new(), t.text_faint),
        },
    };
    ui.cv.text_in(ui.f, PX, R::new(b.x + 312, y + 3, b.w - 312, 20), &status, col);
    y += 36;
    // вид и страница
    let mut x = b.x;
    for (k, name) in KINDS {
        let w = ui.w(PX, name) + 22;
        ui.button(R::new(x, y, w, 24), name, "", Tone::Ghost, s.kind == *k, true, Act::StoreKind(k));
        x += w + 6;
    }
    y += 30;
    x = b.x;
    let upd = s.updates();
    for (p, name) in [("all", crate::i18n::tr("каталог").to_string()), ("installed", crate::i18n::tr("поставлено").to_string()), ("updates", if upd > 0 { crate::tf!("обновления · {}", "updates · {}", "atualizações · {}", upd) } else { crate::i18n::tr("обновления").to_string() })] {
        let w = ui.w(PX, &name) + 22;
        ui.button(R::new(x, y, w, 24), &name, "", if p == "updates" && upd > 0 { Tone::Primary } else { Tone::Ghost }, s.page == p, true, Act::StorePage(p));
        x += w + 6;
    }
    y += 34;
    if let Some((m, err)) = &s.msg {
        ui.cv.text_in(ui.f, PX, R::new(b.x, y, b.w, 20), m, if *err { t.warn } else { t.ok });
        y += 26;
    }
    let list = s.shown();
    if list.is_empty() {
        let why = match (&s.load, s.page) {
            (Load::Busy, _) => "загружаю каталог…",
            (Load::Err(_), _) => "каталог недоступен: проверь сеть и нажми ⟳",
            (_, "installed") => "из магазина пока ничего не поставлено",
            (_, "updates") => "всё свежее",
            _ => "ничего не нашлось",
        };
        ui.text_in(PX, R::new(b.x, y, b.w, 20), why, t.text_faint);
        y += 30;
    }
    // карточки по две в ряд: превью 2:1 во всю ширину, под ним имя, автор, две строки описания, кнопка
    let cw = (b.w - 12) / 2;
    let ch = (cw - 16) / 2 + 144;
    for (i, it) in list.iter().enumerate() {
        let cx = b.x + (i as i32 % 2) * (cw + 12);
        card(ui, st, it, R::new(cx, y, cw, ch));
        if i % 2 == 1 || i + 1 == list.len() {
            y += ch + 12;
        }
    }
    y = title(ui, b.x, y + 4, b.w, "своё в магазин");
    ui.wrap(PX, R::new(b.x, y, b.w - 180, 40), "сделал тему, шаблон, модуль бара или программу? пришли pull request в yami-store: после проверки работа появится здесь у всех", t.text_dim, 2);
    ui.button(R::new(b.right() - 170, y + 6, 170, 28), "как прислать", "about", Tone::Plain, false, true, Act::StoreLink(crate::store::REPO.to_string()));
}

fn short_signer(s: &str) -> String {
    let n = s.split('@').next().unwrap_or(s);
    n.split('+').next_back().unwrap_or(n).to_string()
}

/// превью клетками или заглушка: значок вида
fn preview(ui: &mut Ui, st: &State, it: &Item, r: R) {
    let t = ui.t;
    match st.store.thumbs.get(&it.id).and_then(|x| x.as_ref()) {
        Some(img) => ui.cv.image_fast(img, r),
        None => {
            ui.cv.fill(r, t.surface_hi.lerp(t.bg, 0.5));
            let icon = match it.kind.as_str() {
                "module" => "grid",
                "script" => "term",
                "theme" => "drop",
                _ => "text",
            };
            ui.cv.icon(icon, r.x + r.w / 2 - 14, r.y + r.h / 2 - 14, 4, t.border);
        }
    }
}

fn card(ui: &mut Ui, st: &State, it: &Item, r: R) {
    let t = ui.t;
    let s = &st.store;
    let got = s.got.contains_key(&it.id);
    let upd = s.update(it);
    ui.cv.fill(r, if got { t.surface_hi } else { t.surface });
    ui.zone(R::new(r.x, r.y, r.w, r.h - 40), Act::StoreOpen(it.id.clone()), Cur::Pointer);
    let pr = R::new(r.x + 8, r.y + 8, r.w - 16, (r.w - 16) / 2);
    preview(ui, st, it, pr);
    if it.official {
        let tag = R::new(pr.x + 6, pr.y + 6, ui.w(PX, "официально") + 14, 20);
        ui.cv.fill(tag, t.red);
        ui.text_in(PX, R::new(tag.x + 7, tag.y, tag.w, tag.h), "официально", t.on_accent);
    }
    let mut y = pr.bottom() + 8;
    ui.cv.text_in(ui.f, PX, R::new(r.x + 8, y, r.w - 16, 20), pick(&it.name), t.text_hi);
    y += 20;
    let by = format!("{} · {}", crate::i18n::tr(kind_name(&it.kind)), it.author);
    ui.cv.text_in(ui.f, PX, R::new(r.x + 8, y, r.w - 16, 18), &by, t.text_faint);
    y += 20;
    ui.wrap(PX, R::new(r.x + 8, y, r.w - 16, 36), pick(&it.summary), t.text_dim, 2);
    let br = R::new(r.x + 8, r.bottom() - 34, r.w - 16, 26);
    let busy = s.busy.as_ref().is_some_and(|b| b.0 == it.id);
    if busy {
        ui.button(br, "ставлю…", "", Tone::Plain, true, false, Act::Block);
    } else if upd {
        ui.button(br, &crate::tf!("обновить до {}", "update to {}", "atualizar para {}", it.version), "down", Tone::Primary, false, s.busy.is_none(), Act::StoreInstall(it.id.clone()));
    } else if got {
        ui.button(br, "поставлено · подробнее", "check", Tone::Ghost, true, true, Act::StoreOpen(it.id.clone()));
    } else {
        ui.button(br, "поставить", "down", Tone::Plain, false, s.busy.is_none(), Act::StoreInstall(it.id.clone()));
    }
}

fn details(ui: &mut Ui, st: &State, it: &Item, b: R) {
    let t = ui.t;
    let s = &st.store;
    let got = s.got.get(&it.id);
    ui.button(R::new(b.x, b.y, 140, 26), "магазин", "left", Tone::Ghost, false, true, Act::StoreBack);
    let mut y = b.y + 36;
    let pw = b.w.min(480);
    preview(ui, st, it, R::new(b.x, y, pw, pw / 2));
    y += pw / 2 + 12;
    ui.cv.text_in(ui.f, PX24, R::new(b.x, y, b.w, 28), pick(&it.name), t.text_hi);
    y += 30;
    // кто, какая версия, лицензия, сколько весит (у модуля yami — без размера: ставит установщик)
    let mut meta = vec![it.author.clone(), it.version.clone()];
    if !it.license.is_empty() {
        meta.push(it.license.clone());
    }
    if it.size() > 0 {
        meta.push(human(it.size()));
    }
    ui.cv.text_in(ui.f, PX, R::new(b.x, y, b.w, 20), &meta.join(" · "), t.text_faint);
    y += 26;
    let mut tags = vec![crate::i18n::tr(kind_name(&it.kind)).to_string()];
    if it.official {
        tags.push(crate::i18n::tr("официально").to_string());
    }
    tags.extend(it.tags.iter().filter(|t| *t != "official" && **t != it.kind).take(6).cloned());
    let mut x = b.x;
    for tg in &tags {
        let w = ui.f.width(PX, tg) + 14;
        ui.cv.fill(R::new(x, y, w, 20), t.surface_hi);
        ui.cv.text_in(ui.f, PX, R::new(x + 7, y, w, 20), tg, t.text_dim);
        x += w + 6;
    }
    y += 30;
    if it.runs() {
        ui.cv.fill(R::new(b.x, y, b.w, 46), t.warn.fade(0.14));
        ui.wrap(PX, R::new(b.x + 8, y + 3, b.w - 16, 40), "запускает программу на этом компьютере: проверено владельцем yami, но ставь то, чему доверяешь", t.warn, 2);
        y += 54;
    }
    let desc = pick(&it.description);
    let text = if desc.is_empty() { pick(&it.summary) } else { desc };
    for para in text.split('\n').filter(|p| !p.trim().is_empty()).take(8) {
        let h = ui.wrap(PX, R::new(b.x, y, b.w, 200), para, t.text, 10);
        y += h.max(20) + 6;
    }
    if let Some(n) = it.template.as_ref().map(|x| x.needs.clone()).filter(|n| !n.is_empty()) {
        ui.text_in(PX, R::new(b.x, y, b.w, 18), "в конфиг программы добавь строку:", t.text_faint);
        y += 22;
        ui.cv.fill(R::new(b.x, y, b.w, 26), t.code_bg);
        ui.cv.text_in(ui.f, PX, R::new(b.x + 6, y + 3, b.w - 12, 20), &n, t.text);
        y += 34;
    }
    if let Some((id, step)) = &s.busy {
        if *id == it.id {
            ui.cv.text_in(ui.f, PX, R::new(b.x, y, b.w, 20), step, t.text_dim);
            y += 26;
        }
    }
    if let Some((m, err)) = &s.msg {
        ui.cv.text_in(ui.f, PX, R::new(b.x, y, b.w, 20), m, if *err { t.warn } else { t.ok });
        y += 26;
    }
    // действия
    let busy = s.busy.is_some();
    let mut x = b.x;
    let bw = 170;
    let mut btn = |ui: &mut Ui, label: &str, icon: &str, tone: Tone, act: Act| {
        ui.button(R::new(x, y, bw, 28), label, icon, tone, false, !busy, act);
        x += bw + 8;
    };
    if got.is_none() {
        btn(ui, "поставить", "down", Tone::Primary, Act::StoreInstall(it.id.clone()));
    } else {
        if s.update(it) {
            btn(ui, "обновить", "down", Tone::Primary, Act::StoreInstall(it.id.clone()));
        }
        if it.kind == "script" {
            btn(ui, "в бар", "menu", Tone::Plain, Act::StoreBar(it.id.clone()));
        }
        if it.kind == "theme" {
            btn(ui, "применить", "drop", Tone::Plain, Act::StoreApply(it.id.clone()));
        }
        btn(ui, "убрать", "trash", Tone::Ghost, Act::StoreRemove(it.id.clone()));
    }
    if it.homepage.starts_with("https://") {
        btn(ui, "страница", "about", Tone::Ghost, Act::StoreLink(it.homepage.clone()));
    }
    let _ = y;
}
