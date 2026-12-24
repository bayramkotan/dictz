"""Keyboard shortcuts — the same list in both editions (``dictz-rs/src/shortcuts.rs``).

0.3.6: every one can be changed (Tercihler → Kısayollar). The changes are
the setting ``hotkeys.app_shortcuts``: ``"id=Keys"`` lines, only for the
ones that differ from the default; an empty ``Keys`` switches one off.
"""
from __future__ import annotations

# (id, default keys, description)
ACTIONS: list[tuple[str, str, str]] = [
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
    ("copy_article", "Ctrl+Shift+A", "Makaleyi metin olarak kopyala"),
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
]
DEFAULTS: dict[str, str] = {i: k for i, k, _d in ACTIONS}

# the help table: the changeable ones plus the fixed ones
FIXED: list[tuple[str, str]] = [
    ("Enter", "Ara (sonuç yoksa “Bunu mu demek istediniz?”)"),
    ("Ctrl+C+C", "Başka bir programda seçili kelimeyi ara"),
]

# kept for the help and the tests: (keys, description) with the defaults
SHORTCUTS: list[tuple[str, str]] = FIXED[:1] + [(k, d) for _i, k, d in ACTIONS] + FIXED[1:]


def overrides(lines) -> dict[str, str]:
    """``["anki=Ctrl+K", "print="]`` → ``{"anki": "Ctrl+K", "print": ""}``
    (unknown ids dropped)."""
    out: dict[str, str] = {}
    for line in lines or []:
        ident, sep, keys = str(line).partition("=")
        ident = ident.strip()
        if sep and ident in DEFAULTS:
            out[ident] = keys.strip()
    return out


def effective(lines) -> dict[str, str]:
    """Every id with the keys in use ("" = switched off)."""
    out = dict(DEFAULTS)
    out.update(overrides(lines))
    return out


def to_lines(keys: dict[str, str]) -> list[str]:
    """The setting's lines: only what differs from the default, in list order."""
    return [f"{i}={keys[i]}" for i, d, _ in ACTIONS if i in keys and keys[i] != d]


def conflicts(keys: dict[str, str]) -> dict[str, list[str]]:
    """Keys used by more than one action: ``{"Ctrl+D": ["favorite", "x"]}``."""
    seen: dict[str, list[str]] = {}
    for i, _d, _ in ACTIONS:
        k = keys.get(i, "")
        if k:
            seen.setdefault(k.lower(), []).append(i)
    return {k: v for k, v in seen.items() if len(v) > 1}


def rows(lines) -> list[tuple[str, str]]:
    """(keys, description) for the help with the user's changes."""
    keys = effective(lines)
    return FIXED[:1] + [(keys[i] or "—", d) for i, _k, d in ACTIONS] + FIXED[1:]
