//! Keyboard shortcuts — the same list as the Python edition
//! (`dictz/core/shortcuts.py`, checked by `tests/parity.rs`).
//!
//! 0.3.6: every one can be changed; the setting `hotkeys.app_shortcuts`
//! holds `"id=Keys"` lines for the ones that differ from the default.

use std::collections::HashMap;

/// (id, default keys, description).
pub const ACTIONS: &[(&str, &str, &str)] = &[
    ("focus_search", "Ctrl+F", "Arama kutusuna odaklan"),
    ("search_new_tab", "Ctrl+Return", "Yeni sekmede ara"),
    ("new_tab", "Ctrl+T", "Yeni sekme"),
    ("close_tab", "Ctrl+W", "Sekmeyi kapat"),
    ("next_tab", "Ctrl+Tab", "Sonraki sekme"),
    ("prev_tab", "Ctrl+Shift+Tab", "Önceki sekme"),
    ("back", "Alt+Left", "Geri"),
    ("forward", "Alt+Right", "İleri"),
    ("play_sound", "Alt+S", "Sesi çal"),
    ("random", "Ctrl+R", "Rastgele kelime"),
    ("favorite", "Ctrl+D", "Favorilere ekle / çıkar"),
    ("anki", "Ctrl+Shift+N", "Anki'ye kart olarak gönder"),
    ("copy_word", "Ctrl+Shift+C", "Kelimeyi kopyala"),
    (
        "copy_article",
        "Ctrl+Shift+A",
        "Makaleyi metin olarak kopyala",
    ),
    ("save_article", "Ctrl+S", "Makaleyi HTML olarak kaydet"),
    ("print", "Ctrl+P", "Makaleyi yazdır"),
    ("find", "Ctrl+Shift+F", "Sayfada bul"),
    ("search_articles", "Ctrl+Shift+S", "Makalelerin içinde ara…"),
    ("learn", "Ctrl+Shift+E", "Resimli dersler"),
    ("keyboard", "Ctrl+Shift+K", "Ekran klavyesi"),
    ("find_next", "F3", "Sonraki eşleşme"),
    ("find_prev", "Shift+F3", "Önceki eşleşme"),
    ("zoom_in", "Ctrl+=", "Büyüt"),
    ("zoom_out", "Ctrl+-", "Küçült"),
    ("zoom_reset", "Ctrl+0", "Yakınlaştırmayı sıfırla"),
    ("sidebar", "Ctrl+B", "Yan paneli göster/gizle"),
    ("fullscreen", "F11", "Tam ekran"),
    ("add_dictionary", "Ctrl+O", "Sözlük ekle"),
    ("add_folder", "Ctrl+Shift+O", "Klasör ekle"),
    ("add_link", "Ctrl+Shift+L", "Bağlantıdan sözlük ekle…"),
    ("dictionaries", "Ctrl+M", "Sözlük yöneticisi"),
    ("catalog", "Ctrl+Shift+M", "Sözlük indir (katalog)…"),
    ("preferences", "Ctrl+,", "Tercihler"),
    ("help", "F1", "Kısayollar"),
    ("quit", "Ctrl+Q", "Çıkış"),
];

/// The fixed ones of the help table.
pub const FIXED: &[(&str, &str)] = &[
    ("Enter", "Ara (sonuç yoksa “Bunu mu demek istediniz?”)"),
    ("Ctrl+C+C", "Başka bir programda seçili kelimeyi ara"),
];

/// (keys, description) with the defaults — the help table.
pub fn shortcuts() -> Vec<(String, String)> {
    rows(&[])
}

fn known(id: &str) -> bool {
    ACTIONS.iter().any(|(i, _, _)| *i == id)
}

/// `["anki=Ctrl+K", "print="]` → the changed ids (unknown ones dropped),
/// in the order of the lines.
pub fn overrides(lines: &[String]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for line in lines {
        let Some((id, keys)) = line.split_once('=') else {
            continue;
        };
        let id = id.trim();
        if known(id) {
            match out.iter_mut().find(|(i, _)| i == id) {
                Some(slot) => slot.1 = keys.trim().to_string(),
                None => out.push((id.to_string(), keys.trim().to_string())),
            }
        }
    }
    out
}

/// Every id with the keys in use ("" = switched off), in list order.
pub fn effective(lines: &[String]) -> Vec<(String, String)> {
    let ov: HashMap<String, String> = overrides(lines).into_iter().collect();
    ACTIONS
        .iter()
        .map(|(i, d, _)| {
            (
                i.to_string(),
                ov.get(*i).cloned().unwrap_or_else(|| d.to_string()),
            )
        })
        .collect()
}

/// The setting's lines: only what differs from the default.
pub fn to_lines(keys: &[(String, String)]) -> Vec<String> {
    ACTIONS
        .iter()
        .filter_map(|(i, d, _)| {
            let k = keys.iter().find(|(x, _)| x == i)?;
            (k.1 != *d).then(|| format!("{}={}", i, k.1))
        })
        .collect()
}

/// Keys used by more than one action (lower-cased keys → ids).
pub fn conflicts(keys: &[(String, String)]) -> Vec<(String, Vec<String>)> {
    let mut seen: Vec<(String, Vec<String>)> = Vec::new();
    for (i, _, _) in ACTIONS {
        let k = keys
            .iter()
            .find(|(x, _)| x == i)
            .map(|(_, k)| k.clone())
            .unwrap_or_default();
        if k.is_empty() {
            continue;
        }
        let low = k.to_lowercase();
        match seen.iter_mut().find(|(x, _)| *x == low) {
            Some(slot) => slot.1.push(i.to_string()),
            None => seen.push((low, vec![i.to_string()])),
        }
    }
    seen.retain(|(_, v)| v.len() > 1);
    seen
}

/// (keys, description) for the help with the user's changes.
pub fn rows(lines: &[String]) -> Vec<(String, String)> {
    let keys = effective(lines);
    let mut out = vec![(FIXED[0].0.to_string(), FIXED[0].1.to_string())];
    for ((_, k), (_, _, d)) in keys.iter().zip(ACTIONS) {
        out.push((
            if k.is_empty() {
                "—".into()
            } else {
                k.clone()
            },
            d.to_string(),
        ));
    }
    out.push((FIXED[1].0.to_string(), FIXED[1].1.to_string()));
    out
}
