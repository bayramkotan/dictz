"""dictz application entry point (also installed as the short name ``dct``).

    dictz / dct            launch the GUI
    dictz FILE...          add dictionaries, launch the GUI
    dictz <command> ...    command line (``dictz help``)
    dictz -V               print the version (also -v, --version, --Version)
"""
from __future__ import annotations

import os
import sys
from pathlib import Path

from . import __version__  # single source of truth: dictz/__init__.py

APP_NAME = "dictz"


PORTABLE_DIR = "portable"


def portable_dir() -> Path | None:
    """Portable mode (like GoldenDict): a ``portable`` folder next to the
    program holds all data — settings, dictionary list, index, history — so
    dictz runs from a USB stick without touching the computer. Only for the
    portable build (a pip install has no folder of its own)."""
    if not getattr(sys, "frozen", False):
        return None
    d = Path(sys.executable).resolve().parent / PORTABLE_DIR
    return d if d.is_dir() else None


def user_data_dir() -> Path:
    """Shared with the Rust edition (``dictz-rs/src/paths.rs``)."""
    override = os.environ.get("DICTZ_DATA_DIR")
    if override:
        return Path(override)
    portable = portable_dir()
    if portable is not None:
        return portable
    if sys.platform == "win32":
        base = Path(os.environ.get("APPDATA", Path.home() / "AppData" / "Roaming"))
        return base / APP_NAME
    elif sys.platform == "darwin":
        return Path.home() / "Library" / "Application Support" / APP_NAME
    else:
        xdg = os.environ.get("XDG_DATA_HOME")
        base = Path(xdg) if xdg else Path.home() / ".local" / "share"
        return base / APP_NAME.lower()


def main(argv: list[str] | None = None) -> int:
    """``dictz`` entry point: no arguments (or only files) → window, else CLI."""
    import multiprocessing

    # a frozen (PyInstaller) build starts its worker processes through this exe
    multiprocessing.freeze_support()
    args = list(sys.argv[1:] if argv is None else argv)
    from .cli import is_cli_invocation
    from .cli import main as cli_main
    from .core.autostart import FLAG

    autostart = FLAG in args  # started at log-in: quietly, in the tray
    args = [a for a in args if a != FLAG]
    if is_cli_invocation(args):
        _attach_console()
        return cli_main(args)
    return run_gui(args, autostart=autostart)


def _attach_console() -> None:
    """The Windows portable build is a windowed exe (no stdout). For CLI
    commands, write to the console it was started from, like the Rust edition."""
    if sys.platform != "win32" or sys.stdout is not None:
        return
    try:
        import ctypes

        if not ctypes.windll.kernel32.AttachConsole(-1):  # ATTACH_PARENT_PROCESS
            return
        sys.stdout = open("CONOUT$", "w", encoding="utf-8", errors="replace")  # noqa: SIM115
        sys.stderr = open("CONOUT$", "w", encoding="utf-8", errors="replace")  # noqa: SIM115
        sys.stdin = open("CONIN$", encoding="utf-8", errors="replace")  # noqa: SIM115
    except Exception:  # noqa: BLE001
        pass


def _hand_over(data_dir: Path, files: list[str], popup: str | None, autostart: bool = False) -> bool:
    """Single instance: pass the request to the running dictz. True = done."""
    from .core.instance import send

    if send(data_dir, {"cmd": "ping"}, timeout=1.0) is None:
        return False
    if autostart:
        return True  # already running: a log-in start changes nothing
    if files:
        send(data_dir, {"cmd": "open", "files": [str(Path(f).absolute()) for f in files]})
    if popup is not None:
        send(data_dir, {"cmd": "popup", "word": popup})
    else:
        send(data_dir, {"cmd": "show"})
    return True


_instance_lock = None  # the single-instance lock, kept for the program's life


def run_gui(files: list[str] | None = None, popup: str | None = None, autostart: bool = False) -> int:
    from PySide6.QtWidgets import QApplication

    from .core.query_manager import QueryManager
    from .storage.history import HistoryStore
    from .storage.indexer import IndexStore
    from .storage.settings import SETTINGS_FILE, Preferences, migrate_from_qsettings

    data_dir = user_data_dir()
    data_dir.mkdir(parents=True, exist_ok=True)
    global _instance_lock
    if Preferences.load(data_dir / SETTINGS_FILE)["general.single_instance"]:
        from .core.instance import InstanceLock

        lock = InstanceLock(data_dir)
        if not lock.acquire():
            # another dictz (either edition) runs — maybe still starting or busy:
            # hand the request over when it answers, never open a second window
            import time

            deadline = time.monotonic() + 15
            while time.monotonic() < deadline and not _hand_over(data_dir, files or [], popup, autostart):
                time.sleep(0.3)
            return 0
        _instance_lock = lock  # held until the program ends
        if _hand_over(data_dir, files or [], popup, autostart):  # an older dictz without the lock
            return 0

    # Interface scale (Preferences → Appearance): Qt reads it before the window exists.
    scale = int(Preferences.load(user_data_dir() / SETTINGS_FILE)["appearance.ui_scale"])
    if scale != 100 and "QT_SCALE_FACTOR" not in os.environ and QApplication.instance() is None:
        os.environ["QT_SCALE_FACTOR"] = f"{scale / 100:.2f}"
        os.environ["DICTZ_QT_SCALE"] = "1"  # set by dictz, not by the user (see _restart_detached)
    from PySide6.QtCore import Qt as _Qt
    from PySide6.QtGui import QGuiApplication

    if QApplication.instance() is None:
        # fractional Windows/Linux scales (125 %, 150 %) stay sharp and exact
        QGuiApplication.setHighDpiScaleFactorRoundingPolicy(_Qt.HighDpiScaleFactorRoundingPolicy.PassThrough)
    guard = _guard(data_dir)
    app = QApplication.instance() or QApplication(sys.argv[:1])
    app.setApplicationName(APP_NAME)
    app.setApplicationVersion(__version__)
    app.setOrganizationName("Bayram Kotan")
    app.setOrganizationDomain("bayramkotan.com")
    from .ui.icons import app_icon

    app.setWindowIcon(app_icon())

    index_store = IndexStore(data_dir / "dictz_index.db")
    index_store.open(thorough=guard.crashed)
    history_store = HistoryStore(data_dir / "dictz_history.db")
    history_store.open(thorough=guard.crashed)

    prefs = Preferences.load(data_dir / SETTINGS_FILE)
    migrate_from_qsettings(prefs)
    from PySide6.QtCore import Qt

    from .core import i18n

    i18n.set_language(prefs["general.language"])
    if i18n.is_rtl():
        app.setLayoutDirection(Qt.LayoutDirection.RightToLeft)
    query_manager = QueryManager(index_store=index_store)

    from .ui.main_window import MainWindow  # after the guard: it decides about the web viewer

    # The window opens at once; dictionaries load in the background.
    window = MainWindow(query_manager, history_store, prefs,
                        startup_files=[Path(f) for f in (files or [])])
    window.autostarted = autostart
    window.start_services(data_dir)
    if not window.starts_hidden():
        window.show()
    window.start_loading()
    # shortcuts made by an older dictz get the current icon (in the background)
    import threading

    from .core.desktop import refresh_shortcut_icons

    threading.Thread(target=refresh_shortcut_icons, args=(data_dir,), daemon=True).start()
    if popup is not None:
        window.popup_lookup(popup)
    if sys.platform != "win32":
        _signals(window)
    rc = app.exec()
    index_store.close()
    history_store.close()
    guard.close()
    _leave(rc)
    return rc


def _signals(window) -> None:
    """Ctrl+C in the terminal and the end of the desktop session close dictz
    like its own Quit: at once, with everything saved."""
    import signal

    from PySide6.QtCore import QSocketNotifier

    # Python sees a signal only when it runs again; the pipe wakes Qt for that
    r, w = os.pipe()
    os.set_blocking(w, False)
    signal.set_wakeup_fd(w)
    window._signal_pipe = QSocketNotifier(r, QSocketNotifier.Type.Read, window)
    window._signal_pipe.activated.connect(lambda *_: os.read(r, 64))

    def end(*_args) -> None:
        window.no_questions = True
        window.quit_app()

    for sig in (signal.SIGINT, signal.SIGTERM, signal.SIGHUP):
        signal.signal(sig, end)


def _guard(data_dir: Path):
    """Errors and crashes are kept in ``crash/`` from here on, and what brought
    dictz down last time is left out (0.4.4) — before Qt starts."""
    from .core import crash

    crash.current = guard = crash.Guard(data_dir).start()
    guard.watch()
    if guard.is_off("gpu"):
        flags = os.environ.get("QTWEBENGINE_CHROMIUM_FLAGS", "")
        os.environ["QTWEBENGINE_CHROMIUM_FLAGS"] = f"{flags} --disable-gpu".strip()
        os.environ.setdefault("QT_QUICK_BACKEND", "software")
    if guard.is_off("web"):
        os.environ["DICTZ_NO_WEBENGINE"] = os.environ["DICTZ_SAFE"] = "1"
    return guard


def _leave(rc: int) -> None:
    """End the process now. Everything is saved; taking Qt, the web engine and
    the voice engine apart while a thread still waits for the network is what
    ended dictz with "stopped working" on closing (before 0.4.4)."""
    import contextlib
    import logging
    import multiprocessing.util
    import threading

    for p in multiprocessing.active_children():
        p.terminate()
    # the workers' queues and semaphores; never waited for longer than a moment
    tidy = threading.Thread(target=multiprocessing.util._exit_function, daemon=True)
    tidy.start()
    tidy.join(1.0)
    if _instance_lock is not None:
        _instance_lock.release()
    logging.shutdown()
    for f in (sys.stdout, sys.stderr):
        if f is not None:
            with contextlib.suppress(OSError, ValueError):
                f.flush()
    os._exit(rc)


if __name__ == "__main__":
    sys.exit(main())
