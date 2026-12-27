"""Exercise tray notification callbacks in a disposable Windows copy of a release executable.

Usage: python scripts/test-tray-window.py path/to/devstackbox.exe
Run in an interactive Windows session with Explorer. Service control uses separate tests.
"""
import argparse
import ctypes
from ctypes import wintypes
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time


def wait_for(condition, description, timeout=12):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        result = condition()
        if result:
            return result
        time.sleep(0.08)
    raise AssertionError(description)


def check_window(executable, directory, https_request=False, transient_owner=False):
    user32 = ctypes.windll.user32
    enum_callback = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    program = directory / "devstackbox.exe"
    shutil.copyfile(executable, program)
    shutil.copyfile(Path(__file__).resolve().parents[1] / "desktop.owner", directory / "desktop.owner")
    if https_request:
        # Exercise the installer's deferred request without trusting a CA. The
        # orphan-site guard must stop provisioning inside the desktop process.
        config = directory / "profile" / "config"
        config.mkdir(parents=True)
        (config / "vhosts.json").write_text("[]")
        (config / "ssl.conf").write_text("ServerName localhost\nServerName orphan.test\n")
        (directory / "https-autosetup").touch()
    env = dict(os.environ, DEVSTACKBOX_DATA_DIR=str(directory / "profile"),
               WEBVIEW2_USER_DATA_FOLDER=str(directory / "webview"))
    if transient_owner:
        # Rust opens this file with share_mode(0). An open reader models a
        # short-lived helper without touching the real installation or CA.
        # Do not pre-create the profile. Setup may hold the lock on first launch.
        with (directory / "desktop.owner").open("rb"):
            process = subprocess.Popen([str(program)], cwd=directory, env=env)
            time.sleep(1)
    else:
        process = subprocess.Popen([str(program)], cwd=directory, env=env)

    def relaunch(count=1):
        # Same executable and no arguments, as used by the Start menu shortcut.
        children = []
        try:
            for _ in range(count):
                children.append(subprocess.Popen([str(program)], cwd=directory, env=env))
            for child in children:
                assert child.wait(timeout=10) == 0, "Secondary launch failed"
            assert process.poll() is None, "Original app exited"
        finally:
            for child in children:
                if child.poll() is None:
                    child.terminate()
                    child.wait(timeout=5)

    def windows():
        found = {}

        @enum_callback
        def collect(hwnd, _):
            pid = wintypes.DWORD()
            user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
            if pid.value == process.pid:
                name = ctypes.create_unicode_buffer(160)
                user32.GetClassNameW(hwnd, name, len(name))
                found[name.value] = hwnd
            return True

        user32.EnumWindows(collect, 0)
        return found

    try:
        wait_for(lambda: (directory / "profile" / "desktop.owner").exists(), "Missing profile lock")
        relaunch(6)
        main = wait_for(lambda: windows().get("Tauri Window"), "Missing main window")
        tray = wait_for(lambda: windows().get("tray_icon_app"), "Missing tray window")
        if https_request:
            error = config / "https-setup-error.txt"
            wait_for(lambda: error.exists() and "orphan.test" in error.read_text(encoding="utf-8"),
                     "Desktop did not process the HTTPS request")
            assert not (config / "https-enabled").exists()
            assert not (config / "https" / "ca").exists()
            assert "#32770" not in windows(), "Unexpected desktop dialog during startup"

        # tray-icon 0.27.0 registers 6002 as the shell notification callback.
        # WM_LBUTTONDOWN, WM_LBUTTONUP and WM_LBUTTONDBLCLK follow Explorer's sequence.
        def click(double=False):
            for message in ([0x201, 0x202, 0x203, 0x202] if double else [0x201, 0x202]):
                assert user32.PostMessageW(tray, 6002, 0, message)
                time.sleep(0.07)

        def restored():
            return user32.IsWindowVisible(main) and not user32.IsIconic(main)

        assert user32.PostMessageW(main, 0x10, 0, 0)  # WM_CLOSE goes through close-to-tray.
        wait_for(lambda: not user32.IsWindowVisible(main), "Close did not hide the window")
        status = subprocess.run([str(program), "--https-status"], cwd=directory, env=env,
                                capture_output=True, timeout=10)
        assert status.returncode == 1, "Maintenance bypassed the desktop owner"
        assert not user32.IsWindowVisible(main), "Maintenance unexpectedly opened the window"
        relaunch(4)
        wait_for(restored, "Start menu did not reopen the hidden window")
        assert user32.PostMessageW(main, 0x10, 0, 0)
        wait_for(lambda: not user32.IsWindowVisible(main), "Close did not hide after relaunch")
        click()
        wait_for(restored, "Single-click did not reopen the hidden window")

        user32.ShowWindow(main, 6)  # SW_MINIMIZE
        wait_for(lambda: user32.IsIconic(main), "Window did not minimize")
        relaunch()
        wait_for(restored, "Start menu did not restore minimized window")
        user32.ShowWindow(main, 6)
        wait_for(lambda: user32.IsIconic(main), "Window did not minimize again")
        click(double=True)
        wait_for(restored, "Double-click did not restore the minimized window")

        relaunch()
        assert restored(), "Visible window disappeared on relaunch"
        user32.ShowWindow(main, 3)  # SW_MAXIMIZE
        click(double=True)
        time.sleep(0.3)
        relaunch()
        assert windows().get("tray_icon_app") == tray, "Relaunch replaced the tray"
        assert restored() and user32.IsZoomed(main), "Double-click lost the maximized state"
        click()
        time.sleep(0.3)
        assert restored(), "Single-click hid the visible window"
        assert windows().get("Tauri Window") == main, "Activation created a different window"

        assert user32.PostMessageW(tray, 6002, 0, 0x205)  # WM_RBUTTONUP
        wait_for(lambda: windows().get("#32768"), "Right-click did not open the native menu")
        assert restored(), "Opening the menu changed window visibility"
        user32.PostMessageW(tray, 0x1f, 0, 0)  # WM_CANCELMODE
        wait_for(lambda: "#32768" not in windows(), "Context menu did not dismiss")
    finally:
        process.terminate()
        process.wait(timeout=10)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executable", type=Path)
    parser.add_argument("--https-request", action="store_true",
                        help="Test deferred installer HTTPS setup with a guarded disposable profile")
    parser.add_argument("--transient-owner", action="store_true",
                        help="Hold the installation marker for the first second of startup")
    args = parser.parse_args()
    if os.name != "nt":
        parser.error("This test needs Windows Explorer.")
    with tempfile.TemporaryDirectory(prefix="dsb-tray-window-",ignore_cleanup_errors=True) as sandbox:
        check_window(args.executable.resolve(strict=True), Path(sandbox), args.https_request,
                     args.transient_owner)
    print("PASS: repeated launches, hidden, minimized, visible and maximized activation and native context menu")
