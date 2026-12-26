"""User preferences — ``settings.json`` in the data folder.

The same file, keys, defaults and limits are used by the Rust edition
(``dictz-rs/src/settings.rs``); ``tests/data/parity/settings_schema.json`` is
checked by both test suites. Unknown keys are preserved on save, so the two
editions never wipe each other's values.

Keys are ``section.name``. Values outside the schema's limits are clamped.
"""
from __future__ import annotations

import contextlib
import json
import os
import tempfile
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from ..core.i18n import LANGUAGES

SETTINGS_FILE = "settings.json"


@dataclass(frozen=True)
class Setting:
    key: str
    kind: str  # bool | int | float | str | choice | color | list
    default: Any
    label: str
    help: str = ""
    min: float | None = None
    max: float | None = None
    choices: tuple[tuple[str, str], ...] = ()


SECTIONS: list[tuple[str, str]] = [
    ("general", "Genel"),
    ("appearance", "Görünüm"),
    ("article", "Makale"),
    ("search", "Arama"),
    ("scan", "Tarama penceresi"),
    ("hotkeys", "Genel kısayollar"),
    ("dictionaries", "Sözlükler"),
    ("center", "Sözlük Merkezi"),
    ("audio", "Ses"),
    ("voice", "Sesli okuma"),
    ("history", "Geçmiş ve Favoriler"),
    ("morphology", "Kök bulma ve harf çevirisi"),
    ("sources", "Ek kaynaklar"),
    ("anki", "Anki"),
]

def _player_choices() -> tuple[tuple[str, str], ...]:
    from ..core.audio import PLAYERS

    return PLAYERS


def _theme_choices() -> tuple[tuple[str, str], ...]:
    from ..core.themes import choices

    return choices()


SCHEMA: list[Setting] = [
    # ------------------------------------------------------------- general
    Setting("general.language", "choice", "auto", "Arayüz dili",
            "Pencerenin sağ üstündeki bayraktan da değiştirilir. Otomatik = sistemin dili.",
            choices=(("auto", "Otomatik (sistem)"),) + tuple((c, n) for c, n, _e, _r in LANGUAGES)),
    Setting("general.restore_tabs", "bool", True, "Açık sekmeleri geri yükle",
            "Kapatırken açık olan sekmeler bir sonraki açılışta yeniden açılır."),
    Setting("general.restore_last_search", "bool", True, "Son aramayı geri yükle",
            "Arama kutusu son yazılan kelimeyle açılır."),
    Setting("general.check_updates_on_start", "bool", False, "Açılışta güncellemeleri denetle",
            "Yeni sürüm varsa durum çubuğunda haber verir (internet gerekir)."),
    Setting("general.confirm_quit", "bool", False, "Çıkarken onay iste"),
    Setting("general.remember_window", "bool", True, "Pencere boyutunu ve konumunu hatırla"),
    Setting("general.always_on_top", "bool", False, "Pencere her zaman üstte"),
    Setting("general.load_in_background", "bool", True, "Sözlükleri arka planda yükle",
            "Pencere hemen açılır; sözlükler yüklendikçe kullanılabilir olur."),
    Setting("general.tray_icon", "bool", True, "Sistem tepsisinde simge göster",
            "Tıklayınca pencere açılır/gizlenir; sağ tık menüsünden tarama açılıp kapatılır."),
    Setting("general.close_to_tray", "bool", False, "Kapatınca tepsiye gizle",
            "Pencere kapatılınca dictz tepside çalışmaya devam eder (tarama ve kısayollar çalışır)."),
    Setting("general.start_in_tray", "bool", False, "Tepside başlat",
            "dictz açılışta pencere göstermeden tepside başlar."),
    Setting("general.autostart", "bool", False, "Sistem açılınca başlat",
            "Bilgisayarda oturum açılınca dictz kendiliğinden, sistem tepsisinde başlar (Windows, Linux, macOS)."),
    Setting("general.single_instance", "bool", True, "Tek kopya çalıştır",
            "dictz ikinci kez açılınca çalışan pencere öne gelir; `dictz popup` / `dictz show` bu kopyaya gider."),
    # ---------------------------------------------------------- appearance
    Setting("appearance.theme", "choice", "auto", "Tema",
            "Otomatik = sistemin açık / koyu rengi. Vurgu rengi varsayılandaysa temanın kendi vurgusu kullanılır.",
            choices=_theme_choices()),
    Setting("appearance.accent_color", "color", "#2563eb", "Vurgu rengi",
            "Bağlantılar, sözlük başlıkları ve seçimler bu renkle gösterilir."),
    Setting("appearance.ui_font_family", "str", "", "Arayüz yazı tipi",
            "Boş = sistem yazı tipi. Rust sürümünde yazı tipi adı veya .ttf/.otf dosya yolu."),
    Setting("appearance.ui_font_size", "int", 13, "Arayüz yazı boyutu", min=8, max=32),
    Setting("appearance.ui_scale", "int", 100, "Arayüz ölçeği",
            "Yüzde: tüm pencereyi büyütür ya da küçültür (yüksek çözünürlüklü ekranlar). Python sürümünde yeniden başlatınca uygulanır.",
            min=50, max=250),
    Setting("appearance.show_toolbar", "bool", True, "Araç çubuğunu göster"),
    Setting("appearance.show_dictionary_bar", "bool", True, "Sözlük çubuğunu göster",
            "Her sözlük için tek tıkla aç/kapat düğmesi."),
    Setting("appearance.show_found_in", "bool", True, "“Bulunduğu sözlükler” panelini göster",
            "Kelimenin geçtiği sözlükler; tıklayınca o makaleye gider."),
    Setting("appearance.show_sidebar", "bool", True, "Yan paneli göster"),
    Setting("appearance.sidebar_side", "choice", "left", "Yan panel konumu",
            choices=(("left", "Sol"), ("right", "Sağ"))),
    Setting("appearance.show_statusbar", "bool", True, "Durum çubuğunu göster"),
    Setting("appearance.tab_title_length", "int", 28, "Sekme başlığı en fazla", "karakter", min=8, max=80),
    # ------------------------------------------------------------- article
    Setting("article.style", "choice", "standard", "Makale düzeni",
            "Satır aralığını, başlık büyüklüğünü ve boşlukları birlikte ayarlar; Kitap tırnaklı yazı tipi kullanır.",
            choices=(("standard", "Standart"), ("compact", "Sıkışık"), ("airy", "Ferah"), ("book", "Kitap"))),
    Setting("article.font_family", "str", "", "Makale yazı tipi",
            "Boş = arayüz yazı tipi. Rust sürümünde yazı tipi adı veya dosya yolu."),
    Setting("article.font_arabic", "str", "", "Arap harfleri için yazı tipi",
            "Boş = makale yazı tipi."),
    Setting("article.font_cjk", "str", "", "Çince, Japonca, Korece için yazı tipi",
            "Boş = makale yazı tipi."),
    Setting("article.font_cyrillic", "str", "", "Kiril ve Yunan harfleri için yazı tipi",
            "Boş = makale yazı tipi."),
    Setting("article.font_indic", "str", "", "Hint yazıları için yazı tipi",
            "Boş = makale yazı tipi."),
    Setting("article.font_hebrew", "str", "", "İbrani harfleri için yazı tipi",
            "Boş = makale yazı tipi."),
    Setting("article.font_size", "int", 15, "Makale yazı boyutu", min=8, max=48),
    Setting("article.line_spacing", "float", 1.45, "Satır aralığı", min=1.0, max=3.0),
    Setting("article.headword_scale", "float", 1.2, "Başlık kelime büyüklüğü",
            "Makale yazı boyutunun katı.", min=1.0, max=3.0),
    Setting("article.zoom", "float", 1.0, "Yakınlaştırma", min=0.5, max=3.0),
    Setting("article.max_width", "int", 0, "Makale en fazla genişliği", "piksel; 0 = tam genişlik",
            min=0, max=4000),
    Setting("article.show_dict_headers", "bool", True, "Sözlük başlıklarını göster"),
    Setting("article.collapsed", "bool", False, "Makaleleri kapalı aç",
            "Her sözlüğün makalesi başlığına tıklanınca açılır."),
    Setting("article.show_images", "bool", True, "Resimleri göster"),
    # 0.2.5a: pictures at their own size by default, like GoldenDict (the old
    # key article.max_image_height, 240 px, made them small; it is not read)
    Setting("article.image_height", "int", 0, "Resim en fazla yüksekliği",
            "piksel; 0 = resmin kendi boyutu (GoldenDict gibi), yalnızca makale genişliğine sığdırılır", min=0, max=4000),
    Setting("article.background", "color", "", "Makale arka planı", "Boş = temanın rengi."),
    Setting("article.text_color", "color", "", "Makale yazı rengi", "Boş = temanın rengi."),
    Setting("article.headword_color", "color", "", "Başlık kelime rengi", "Boş = temanın rengi."),
    Setting("article.link_color", "color", "", "Bağlantı rengi", "Boş = temanın rengi."),
    Setting("article.example_color", "color", "", "Örnek cümle rengi", "Boş = temanın rengi."),
    Setting("article.highlight_color", "color", "#facc15", "Sayfada bul vurgu rengi"),
    Setting("article.double_click", "choice", "search", "Makalede çift tıklayınca",
            "Çift tıklanan kelime aranır (kalemler → kalem, books → book: kök bulma açıksa).",
            choices=(("search", "Bu sekmede ara"), ("new_tab", "Yeni sekmede ara"), ("popup", "Tarama penceresinde ara"),
                     ("off", "Yalnızca seç"))),
    # -------------------------------------------------------------- search
    Setting("search.live", "bool", True, "Yazarken ara",
            "Kapalıysa yalnızca Enter ile aranır (öneriler yine gösterilir)."),
    Setting("search.debounce_ms", "int", 150, "Arama gecikmesi", "milisaniye", min=0, max=2000),
    Setting("search.min_chars", "int", 1, "Öneri için en az harf", min=1, max=10),
    Setting("search.suggestion_limit", "int", 100, "En fazla öneri", min=5, max=1000),
    Setting("search.prefix_fallback", "bool", True, "Tam eşleşme yoksa ile başlayanları göster"),
    Setting("search.fuzzy", "bool", True, "Bulanık arama (“Bunu mu demek istediniz?”)"),
    Setting("search.fuzzy_cutoff", "float", 60.0, "Bulanık eşleşme eşiği", "% benzerlik", min=0, max=100),
    Setting("search.fuzzy_limit", "int", 10, "En fazla bulanık öneri", min=1, max=100),
    Setting("search.fuzzy_fill_below", "int", 10, "Öneri sayısı bunun altındaysa bulanık eşleşme ekle",
            min=0, max=1000),
    Setting("search.max_articles", "int", 100, "Bir aramada en fazla makale", min=1, max=5000),
    Setting("search.enter_new_tab", "bool", False, "Enter sonucu yeni sekmede açsın"),
    Setting("search.select_all_on_focus", "bool", True, "Arama kutusuna gelince metni seç"),
    Setting("search.ignore_case", "bool", True, "Büyük/küçük harf duyarsız eşleşme",
            "Tam eşleşme yoksa büyük/küçük harf farkını yok sayarak arar."),
    Setting("search.ignore_punctuation", "bool", True, "Noktalama ve boşlukları yok say",
            "Tam eşleşme yoksa “ice-cream” “ice cream” ve “icecream”ı da bulur. "
            "Joker karakterler her zaman çalışır: * = herhangi harfler, ? = tek harf."),
    # ---------------------------------------------------------------- scan
    Setting("scan.enabled", "bool", False, "Taramayı aç",
            "Başka bir uygulamada kopyalanan / seçilen kelime açılır pencerede çevrilir."),
    Setting("scan.clipboard", "bool", False, "Her kopyalamada ara",
            "Tek bir Ctrl+C yeter (kopyaladığınız her metin aranır)."),
    Setting("scan.selection", "bool", False, "Seçilen metni ara",
            "Yalnızca Linux: fareyle seçmek yeter (X11; Wayland'da masaüstüne bağlı)."),
    Setting("scan.modifier", "choice", "", "Seçince ara: tuş",
            "Seçilen kelime yalnızca bu tuş basılıyken aranır.",
            choices=(("", "Tuş gerekmez"), ("ctrl", "Ctrl"), ("alt", "Alt"), ("shift", "Shift"))),
    Setting("scan.double_copy_ms", "int", 500, "Ctrl+C+C aralığı", "milisaniye", min=150, max=2000),
    Setting("scan.max_length", "int", 80, "En uzun metin", "karakter; daha uzunu yok sayılır", min=1, max=1000),
    Setting("scan.near_cursor", "bool", True, "Pencereyi imlecin yanında aç"),
    Setting("scan.always_on_top", "bool", True, "Tarama penceresi her zaman üstte"),
    Setting("scan.auto_hide", "bool", True, "Fare çıkınca gizle",
            "Sabitlenmemiş pencere, fare üzerinden ayrılınca kapanır."),
    Setting("scan.hide_delay_ms", "int", 800, "Gizleme gecikmesi", "milisaniye", min=0, max=10000),
    Setting("scan.dictionary_bar", "bool", True, "Tarama penceresinde sözlük çubuğu"),
    Setting("scan.width", "int", 460, "Tarama penceresi genişliği", "piksel", min=280, max=1600),
    Setting("scan.height", "int", 360, "Tarama penceresi yüksekliği", "piksel", min=200, max=1200),
    Setting("scan.record_history", "bool", True, "Taramaları geçmişe kaydet"),
    # ------------------------------------------------------------- hotkeys
    Setting("hotkeys.enabled", "bool", True, "Genel kısayolları kullan",
            "Pencere odakta değilken de çalışır. Wayland'da çoğu masaüstü izin vermez: "
            "masaüstü ayarlarında `dictz show` / `dictz popup` komutuna kısayol atayın."),
    Setting("hotkeys.show_main", "str", "Ctrl+F11", "Ana pencereyi göster/gizle",
            "Örnek: Ctrl+F11, Ctrl+Alt+D. Boş = kapalı."),
    Setting("hotkeys.toggle_scan", "str", "Ctrl+F12", "Taramayı aç/kapat"),
    Setting("hotkeys.lookup_clipboard", "str", "Ctrl+Shift+F11", "Panodaki kelimeyi tarama penceresinde ara"),
    Setting("hotkeys.read_selection", "str", "Ctrl+Shift+F12", "Seçili metni sesli oku",
            "Seçim okunamıyorsa kopyalanan metin okunur."),
    Setting("hotkeys.ctrl_c_c", "bool", True, "Ctrl+C+C ile her programda ara",
            "Başka bir programda kelimeyi seçip Ctrl+C'ye kısa aralıkla iki kez basın (GoldenDict gibi). "
            "Tarama kapalıyken de çalışır."),
    Setting("hotkeys.ctrl_c_c_target", "choice", "popup", "Ctrl+C+C sonucu",
            choices=(("popup", "Tarama penceresinde"), ("main", "Ana pencerede"))),
    Setting("hotkeys.app_shortcuts", "list", [], "Değiştirilmiş kısayollar",
            "Tercihler → Kısayollar tablosunda değiştirilir."),
    # -------------------------------------------------------- dictionaries
    Setting("dictionaries.folders", "list", [], "Sözlük klasörleri",
            "Açılışta bu klasörlerdeki .ifo / .dsl / .dsl.dz / .bgl dosyaları otomatik eklenir."),
    Setting("dictionaries.recursive", "bool", True, "Alt klasörleri de tara"),
    Setting("dictionaries.flat_folders", "list", [], "Alt klasörleri taranmayan klasörler",
            "Sözlük klasörlerinden alt klasörleri taranmayanlar (klasör listesindeki kutu)."),
    Setting("dictionaries.scan_on_startup", "bool", True, "Açılışta klasörleri tara"),
    Setting("dictionaries.reindex_on_change", "bool", True, "Değişen sözlüğün indeksini yenile",
            "Dosya değiştiyse açılışta indeksi yeniden oluşturur."),
    Setting("dictionaries.build_workers", "int", 0, "Aynı anda hazırlanan sözlük",
            "Yeni ya da değişmiş sözlükler ayrı işlemlerde, bu kadarı aynı anda okunur. "
            "0 = otomatik (işlemci sayısı − 1, en çok 4). Her biri ayrıca bellek kullanır.",
            min=0, max=16),
    # -------------------------------------------------- dictionary center
    Setting("center.online", "bool", True, "İnternet kaynaklarını kullan",
            "Kapalıyken Sözlük Merkezi hiçbir sunucuya bağlanmaz; yalnızca önceki listeler görünür."),
    Setting("center.refresh_days", "int", 7, "Katalogları yenileme sıklığı (gün)",
            "Sözlük Merkezi açılınca bu kadar günden eski listeler arka planda yenilenir. 0 = yalnızca elle.",
            min=0, max=365),
    Setting("center.parallel_downloads", "int", 2, "Aynı anda indirme", min=1, max=8),
    Setting("center.install_folder", "str", "", "İndirilen sözlüklerin klasörü",
            "Boş = veri klasöründe dictionaries/<kaynak>/<sözlük>."),
    Setting("center.verify_checksums", "bool", True, "İndirilenlerin sağlamasını denetle",
            "Katalog SHA-256 / SHA-512 / MD5 veriyorsa dosya denetlenir; tutmazsa kurulmaz."),
    Setting("center.keep_archives", "bool", False, "İndirilen arşivi de sakla"),
    Setting("center.add_after_install", "bool", True, "Kurulunca sözlük listesine ekle"),
    Setting("center.show_unknown_license", "bool", True, "Lisansı bilinmeyenleri de göster",
            "Kapalıyken katalog yalnızca açık ya da serbest lisanslı sözlükleri gösterir."),
    Setting("center.proxy", "str", "", "Vekil sunucu (proxy)",
            "Boş = sistemin ayarı; none = doğrudan; ya da http://sunucu:port"),
    Setting("center.speed_limit", "int", 0, "İndirme hızı sınırı", "KB/sn, her indirme için; 0 = sınırsız.",
            min=0, max=1000000),
    Setting("center.timeout", "int", 30, "Bağlantı zaman aşımı (saniye)", min=5, max=300),
    # --------------------------------------------------------------- audio
    Setting("audio.auto_play", "bool", False, "Aramada ilk sesi otomatik çal"),
    Setting("audio.volume", "int", 80, "Ses düzeyi",
            "%100'ün üstü sessiz ses paketlerini yükseltir (en çok %200). Durum çubuğundaki kaydırıcı da bunu değiştirir.",
            min=0, max=200),
    Setting("audio.player", "choice", "auto", "Ses oynatıcısı",
            "Otomatik en iyi sesi veren oynatıcıyı seçer: önce özel oynatıcı komutu (yazılmışsa), sonra kuruluysa "
            "mpv ya da FFplay, Linux'ta VLC ya da MPlayer, sonra dahili oynatıcı, o da olmazsa sistemin oynatıcısı. "
            "Kurulu olmayan bir oynatıcı seçilirse sistemin oynatıcısı açılır ve durum çubuğu bunu söyler.",
            choices=_player_choices()),
    Setting("audio.speed", "float", 1.0, "Çalma hızı",
            "1 = normal. Son heceleri daha iyi duymak için yavaşlatın (0.5–1.5).", min=0.5, max=1.5),
    Setting("audio.command", "str", "", "Özel oynatıcı komutu",
            "Oynatıcı “Özel komut” ya da “Otomatik” iken kullanılır (GoldenDict'teki dış program gibi). "
            "Program adı yeter, örn. mplayer; {file} = ses dosyası, {volume} ve {speed} de yazılabilir. "
            "Örnek: mpv --no-video --speed={speed} {file}"),
    # --------------------------------------------------------------- voice (0.3.8)
    Setting("voice.enabled", "bool", True, "Yapay zekâ sesiyle oku",
            "Kelime sözlüğün dilinde okunur: İngilizce kelime İngilizce, Türkçe kelime Türkçe sesle. Piper sesleri "
            "bu bilgisayarda çalışır; bir dilin sesi (70–130 MB) ilk okumada bir kez indirilir, sonra internetsiz okur."),
    Setting("voice.speaker", "bool", True, "Kelimenin yanında hoparlör",
            "Her makalenin başlığındaki kelimenin yanında 🔊; sözlükte ses dosyası olmasa da okur."),
    Setting("voice.no_sound", "bool", True, "Ses dosyası yoksa yapay zekâ sesi",
            "Sayfada ses dosyası yokken “Sesi çal” (Alt+S) kelimeyi yapay zekâ sesiyle okur."),
    Setting("voice.auto", "bool", False, "Kelime açılınca sesli oku",
            "Sözlüğün kendi sesi çalınmadıysa ilk makalenin kelimesi okunur."),
    Setting("voice.speed", "float", 1.0, "Okuma hızı", "1 = normal (0.5–2).", min=0.5, max=2.0),
    Setting("voice.ask", "bool", True, "İndirmeden önce sor",
            "Bir dilin sesi yokken önce boyutu söylenip sorulur."),
    Setting("voice.voices", "list", [], "Seçilen sesler",
            "Her satır: dil = ses, örn. en = en_GB-alan-medium; off o dili okumaz. Yazılmayan dil varsayılan sesi kullanır."),
    Setting("voice.folder", "str", "", "Ses modelleri klasörü", "Boş = veri klasöründeki voices klasörü."),
    # ------------------------------------------------------------- history
    Setting("history.enabled", "bool", True, "Arama geçmişini kaydet"),
    Setting("history.limit", "int", 200, "Yan panelde gösterilen geçmiş", min=10, max=5000),
    Setting("history.max_entries", "int", 10000, "Veritabanında tutulan en fazla kayıt",
            "Eskiler silinir.", min=100, max=1000000),
    Setting("history.clear_on_exit", "bool", False, "Çıkarken geçmişi temizle"),
    Setting("history.favorites_limit", "int", 500, "Yan panelde gösterilen favori", min=10, max=10000),
    # ---------------------------------------------------------- morphology (0.3.6)
    Setting("morphology.enabled", "bool", True, "Kelimenin kökünü de ara",
            "Tam eşleşme yoksa kökü aranır: kalemler → kalem, books → book, went → go."),
    Setting("morphology.builtin", "bool", True, "Yerleşik kurallar (İngilizce, Türkçe)"),
    Setting("morphology.always", "bool", False, "Tam eşleşme olsa da kökü göster"),
    Setting("morphology.folders", "list", [], "Hunspell klasörleri",
            "xx_YY.aff + xx_YY.dic dosyaları (LibreOffice, Firefox). Linux'ta /usr/share/hunspell kendiliğinden okunur."),
    Setting("morphology.disabled", "list", [], "Kullanılmayan Hunspell sözlükleri", "Her satıra bir ad, örn. en_GB"),
    Setting("morphology.transliteration", "list", [], "Harf çevirisi",
            "Latin harfleriyle yazılan kelime bu alfabelerde de aranır. Her satıra bir kod: "
            "ru, uk, be, el, de, ar (Buckwalter), ja-hira, ja-kata"),
    # ------------------------------------------------------------- sources (0.3.6)
    Setting("sources.sound_dirs", "list", [], "Ses klasörleri",
            "Kelimeyle aynı adlı ses dosyaları (house.mp3, kalem.ogg) makalede 🔊 olarak çıkar."),
    Setting("sources.online", "bool", True, "Çevrimiçi kaynakları kullan",
            "Kapalıyken Wikipedia, DICT, Lingua Libre, Forvo, web siteleri ve programlar sorulmaz."),
    Setting("sources.timeout", "int", 8, "Çevrimiçi kaynak zaman aşımı (saniye)", min=2, max=60),
    Setting("sources.wikipedia", "list", [], "Wikipedia / MediaWiki",
            "Her satıra bir dil kodu (en, tr) ya da bir MediaWiki adresi (https://tr.wiktionary.org/w). "
            "İsterseniz başına ad: Vikisözlük | https://tr.wiktionary.org/w"),
    Setting("sources.websites", "list", [], "Web siteleri",
            "Her satır: Ad | adres; %GDWORD% kelimenin yerine geçer. Makalede bağlantı olarak çıkar."),
    Setting("sources.dict_servers", "list", [], "DICT sunucuları",
            "Her satıra bir sunucu: dict://dict.org ya da dict://dict.org/wn (yalnızca bir veritabanı)."),
    Setting("sources.programs", "list", [], "Programlar",
            "Her satır: Ad | komut; %GDWORD% kelime. Programın çıktısı (metin ya da HTML) makale olur."),
    Setting("sources.lingualibre", "list", [], "Lingua Libre dilleri",
            "Wikimedia Commons'taki telaffuzlar. Her satıra bir ISO 639-3 kodu: eng, tur, fra, deu"),
    Setting("sources.forvo_key", "str", "", "Forvo API anahtarı", "api.forvo.com'dan alınır."),
    Setting("sources.forvo_langs", "list", [], "Forvo dilleri", "Her satıra bir dil kodu: en, tr, de"),
    # ---------------------------------------------------------------- anki (0.3.6)
    Setting("anki.enabled", "bool", False, "Anki'ye gönder",
            "Ctrl+Shift+N ya da makalede sağ tık: kelime ve makale yeni bir kart olur. "
            "Anki'de AnkiConnect eklentisi (2055492159) kurulu ve Anki açık olmalı."),
    Setting("anki.url", "str", "http://127.0.0.1:8765", "AnkiConnect adresi"),
    Setting("anki.deck", "str", "dictz", "Deste"),
    Setting("anki.model", "str", "Basic", "Not türü"),
    Setting("anki.front_field", "str", "Front", "Ön yüz alanı"),
    Setting("anki.back_field", "str", "Back", "Arka yüz alanı"),
    Setting("anki.tags", "str", "dictz", "Etiketler", "Boşlukla ayrılır."),
    Setting("anki.sound", "bool", True, "Kartın arkasına telaffuzu da koy"),
    Setting("anki.allow_duplicates", "bool", False, "Aynı kartı yeniden eklemeye izin ver"),
]

SCHEMA_BY_KEY: dict[str, Setting] = {s.key: s for s in SCHEMA}

# Window / session state (not shown in Preferences).
STATE_DEFAULTS: dict[str, Any] = {
    "state.last_search": "",
    "state.sidebar_width": 230,
    "state.open_tabs": [],
    "state.current_tab": 0,
    # the From / To filter of the dictionary bar (0.3.3); "" = any language
    "state.toured": False,  # the first-run questions were shown
    "state.pair_from": "",
    "state.pair_to": "",
    "state.pair_both": False,
    "state.layout_version": 0,
}

# v0.1.4: the compact layout. Settings still at the old (larger) defaults move to
# the new ones once; values the user chose are kept. Same table in the Rust edition.
LAYOUT_VERSION = 3  # 3: auto-play switched off once (the toolbar sound button replaces it)
OLD_DEFAULTS: dict[str, tuple[Any, Any]] = {
    "appearance.ui_font_size": (14, 13),
    "article.font_size": (16, 15),
    "article.line_spacing": (1.6, 1.45),
    "article.headword_scale": (1.4, 1.2),
    "state.sidebar_width": (280, 230),
}


def schema_as_json() -> list[dict]:
    """Serialisable schema (shared with the Rust edition's parity test)."""
    out = []
    for s in SCHEMA:
        d: dict[str, Any] = {"key": s.key, "kind": s.kind, "default": s.default, "label": s.label,
                             "help": s.help}
        if s.min is not None:
            d["min"] = s.min
        if s.max is not None:
            d["max"] = s.max
        if s.choices:
            d["choices"] = [list(c) for c in s.choices]
        out.append(d)
    return out


def coerce(setting: Setting, value: Any) -> Any:
    """Validate/convert ``value``; raises ValueError when impossible."""
    k = setting.kind
    if k == "bool":
        if isinstance(value, bool):
            return value
        if isinstance(value, str) and value.strip().lower() in ("1", "true", "yes", "on", "evet"):
            return True
        if isinstance(value, str) and value.strip().lower() in ("0", "false", "no", "off", "hayır", "hayir"):
            return False
        if isinstance(value, (int, float)):
            return bool(value)
        raise ValueError(f"{setting.key}: expected true/false, got {value!r}")
    if k in ("int", "float"):
        try:
            v = float(value)
        except (TypeError, ValueError):
            raise ValueError(f"{setting.key}: expected a number, got {value!r}") from None
        if setting.min is not None:
            v = max(setting.min, v)
        if setting.max is not None:
            v = min(setting.max, v)
        return int(round(v)) if k == "int" else float(v)
    if k == "choice":
        allowed = [c[0] for c in setting.choices]
        if str(value) not in allowed:
            raise ValueError(f"{setting.key}: one of {', '.join(allowed)}, got {value!r}")
        return str(value)
    if k == "color":
        v = str(value).strip()
        if not v and setting.default == "":
            return ""  # the theme's colour
        if len(v) == 7 and v.startswith("#") and all(c in "0123456789abcdefABCDEF" for c in v[1:]):
            return v.lower()
        raise ValueError(f"{setting.key}: expected #rrggbb, got {value!r}")
    if k == "list":
        if isinstance(value, str):
            return [p.strip() for p in value.split(os.pathsep) if p.strip()] if value.strip() else []
        if isinstance(value, (list, tuple)):
            return [str(v) for v in value]
        raise ValueError(f"{setting.key}: expected a list")
    return "" if value is None else str(value)


@dataclass
class Preferences:
    path: Path | None = None
    values: dict[str, Any] = field(default_factory=dict)
    _raw: dict = field(default_factory=dict, repr=False)

    # ------------------------------------------------------------ io
    @classmethod
    def defaults(cls) -> Preferences:
        p = cls()
        p.values = {s.key: _copy(s.default) for s in SCHEMA}
        p.values.update({k: _copy(v) for k, v in STATE_DEFAULTS.items()})
        return p

    @classmethod
    def load(cls, path: Path | str | None = None) -> Preferences:
        if path is None:
            from ..app import user_data_dir

            path = user_data_dir() / SETTINGS_FILE
        p = cls.defaults()
        p.path = Path(path)
        try:
            raw = json.loads(p.path.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            raw = {}
        if not isinstance(raw, dict):
            raw = {}
        p._raw = raw
        for key in list(p.values):
            section, name = key.split(".", 1)
            sec = raw.get(section)
            if isinstance(sec, dict) and name in sec:
                setting = SCHEMA_BY_KEY.get(key)
                with contextlib.suppress(ValueError):
                    p.values[key] = coerce(setting, sec[name]) if setting else sec[name]
        # "Sistem oynatıcısını kullan" (before v0.2.1) became audio.player = system
        audio = raw.get("audio")
        if isinstance(audio, dict) and audio.get("system_player") is True and "player" not in audio:
            p.values["audio.player"] = "system"
        # 0.3.6: Ctrl+C+C moved to the shortcuts (it works with the scan off too)
        scan = raw.get("scan")
        hot = raw.get("hotkeys")
        if isinstance(scan, dict) and scan.get("ctrl_c_c") is False and not (isinstance(hot, dict) and "ctrl_c_c" in hot):
            p.values["hotkeys.ctrl_c_c"] = False
        version = int(p.values.get("state.layout_version") or 0)
        if raw and version < LAYOUT_VERSION:
            if version < 2:
                for key, (old, new) in OLD_DEFAULTS.items():
                    if p.values.get(key) == old:
                        p.values[key] = new
            if version < 3:
                # sounds play only when asked (his words: "ben basmadan çalmasın");
                # Tercihler → Ses can switch it on again
                p.values["audio.auto_play"] = False
            p.values["state.layout_version"] = LAYOUT_VERSION
        elif not raw:
            p.values["state.layout_version"] = LAYOUT_VERSION
        return p

    def exists(self) -> bool:
        return self.path is not None and self.path.exists()

    def save(self) -> None:
        if self.path is None:
            return
        raw = dict(self._raw)
        # re-read so keys written meanwhile by the other edition survive
        try:
            disk = json.loads(self.path.read_text(encoding="utf-8"))
            if isinstance(disk, dict):
                raw = disk
        except (OSError, ValueError):
            pass
        for key, value in self.values.items():
            section, name = key.split(".", 1)
            sec = raw.get(section)
            if not isinstance(sec, dict):
                sec = {}
                raw[section] = sec
            sec[name] = value
        self._raw = raw
        self.path.parent.mkdir(parents=True, exist_ok=True)
        fd, tmp = tempfile.mkstemp(prefix=".settings-", dir=str(self.path.parent))
        with os.fdopen(fd, "w", encoding="utf-8") as f:
            json.dump(raw, f, ensure_ascii=False, indent=2, sort_keys=True)
            f.write("\n")
        os.replace(tmp, self.path)

    # ------------------------------------------------------------ access
    def __getitem__(self, key: str) -> Any:
        return self.values[key]

    def get(self, key: str, default: Any = None) -> Any:
        return self.values.get(key, default)

    def set(self, key: str, value: Any, save: bool = False) -> Any:
        setting = SCHEMA_BY_KEY.get(key)
        if setting is None and key not in STATE_DEFAULTS:
            raise KeyError(f"unknown setting: {key}")
        v = coerce(setting, value) if setting else value
        self.values[key] = v
        if save:
            self.save()
        return v

    def reset(self, key: str | None = None) -> None:
        if key is None:
            fresh = Preferences.defaults().values
            self.values.update(fresh)
            return
        setting = SCHEMA_BY_KEY.get(key)
        if setting is None:
            raise KeyError(f"unknown setting: {key}")
        self.values[key] = _copy(setting.default)

    def copy(self) -> Preferences:
        return Preferences(self.path, {k: _copy(v) for k, v in self.values.items()}, dict(self._raw))

    def export(self) -> dict:
        out: dict = {}
        for key, value in self.values.items():
            section, name = key.split(".", 1)
            out.setdefault(section, {})[name] = value
        return out

    def import_dict(self, data: dict) -> list[str]:
        """Apply values from an exported dict. Returns error messages."""
        errors = []
        for section, sec in data.items():
            if not isinstance(sec, dict):
                continue
            for name, value in sec.items():
                key = f"{section}.{name}"
                try:
                    self.set(key, value)
                except (KeyError, ValueError) as exc:
                    errors.append(str(exc))
        return errors


def _copy(v: Any) -> Any:
    return list(v) if isinstance(v, list) else v


def migrate_from_qsettings(prefs: Preferences) -> bool:
    """One-time import of the pre-0.0.7 Qt settings. Returns True if done."""
    if prefs.exists():
        return False
    try:
        from PySide6.QtCore import QSettings
    except ImportError:
        return False
    qs = QSettings()
    mapping = {
        "ui/theme": "appearance.theme",
        "ui/font_family": "appearance.ui_font_family",
        "ui/font_size": "appearance.ui_font_size",
        "ui/zoom_factor": "article.zoom",
        "search/debounce_ms": "search.debounce_ms",
        "ui/show_sidebar": "appearance.show_sidebar",
        "ui/sidebar_width": "state.sidebar_width",
        "search/last": "state.last_search",
    }
    found = False
    for old, new in mapping.items():
        if qs.contains(old):
            found = True
            with contextlib.suppress(KeyError, ValueError):
                prefs.set(new, qs.value(old))
    if found:
        prefs.save()
    return found
