"""Windows interactive regression. Only copies, randomly assigned private ports and disposable data."""
import argparse
import ctypes
from ctypes import wintypes as w
import json
import os
from pathlib import Path
import shutil
import socket
import subprocess as sp
import tempfile
import time

repo = Path(__file__).resolve().parents[1]
user = ctypes.windll.user32
callback = ctypes.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)


def wait(check, timeout=20):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        value = check()
        if value:
            return value
        time.sleep(.1)
    raise RuntimeError("Timed out waiting for " + str(check))


def windows(pid, parent=None):
    found = []

    @callback
    def collect(hwnd, _):
        owner = w.DWORD()
        user.GetWindowThreadProcessId(hwnd, ctypes.byref(owner))
        if owner.value == pid:
            cls, text = ctypes.create_unicode_buffer(100), ctypes.create_unicode_buffer(500)
            user.GetClassNameW(hwnd, cls, 100)
            user.SendMessageW(hwnd, 0xD, 500, ctypes.byref(text))
            found.append((hwnd, cls.value, text.value, user.GetDlgCtrlID(hwnd)))
        return True
    if parent:
        user.EnumChildWindows(parent, collect, 0)
    else:
        user.EnumWindows(collect, 0)
    return found


def port():
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


def run(root, runtimes, executable):
    profile = root / "profile"
    config = profile / "config"
    logs = profile / "logs"
    data = profile / "mysql-data"
    for d in [config, logs, data, root/"www"]:
        d.mkdir(parents=True)
    program = root / "devstackbox.exe"
    shutil.copyfile(executable, program)
    shutil.copyfile(repo/"desktop.owner", root/"desktop.owner")
    for name in ("mysql", "apache"):
        shutil.copytree(runtimes/name, root/name, ignore=shutil.ignore_patterns("data", "logs"))
    mysql = root/"mysql/bin/mysql.exe"
    mysqld = root/"mysql/bin/mysqld.exe"
    tcp = port()
    cnf = config/"my.cnf"
    cnf.write_text(f"[mysqld]\nport={tcp}\nbasedir={(root/'mysql').as_posix()}\ndatadir={data.as_posix()}\nbind-address=127.0.0.1\nmysqlx=0\n[client]\nport={tcp}\n")
    env = dict(os.environ, DEVSTACKBOX_DATA_DIR=str(profile), WEBVIEW2_USER_DATA_FOLDER=str(root/"webview"))
    flags = sp.CREATE_NO_WINDOW
    args = ["--no-defaults", "--protocol=TCP", "-h127.0.0.1", f"-P{tcp}", "-uroot"]
    cmd = [mysql, *args, "-NB", "--raw", "--skip-reconnect", "--unbuffered"]
    log = (root/"fixture.log").open("w")
    app = db = http = client = None

    def sql(statement):
        result = sp.run(cmd, input=statement+";\nSELECT 'end_marker';\n", text=True,
                        capture_output=True, creationflags=flags, timeout=10, check=True)
        assert result.stdout.endswith("end_marker\n")
        return result.stdout.removesuffix("end_marker\n").strip()

    def verified():
        try:
            return db.poll() is None and Path(sql("SELECT @@datadir")).resolve() == data.resolve()
        except (sp.SubprocessError, AssertionError):
            return False

    def start_db():
        nonlocal db
        db = sp.Popen([mysqld, f"--defaults-file={cnf}"], stdout=log, stderr=log, creationflags=flags)
        wait(verified)

    def start_app():
        nonlocal app
        app = sp.Popen([program], cwd=root, env=env, stdout=log, stderr=log)
        main = wait(lambda: find("Tauri Window"))
        wait(lambda: find("tray_icon_app"))
        time.sleep(1.5)
        return main

    def find(cls):
        return next((h for h, name, _, _ in windows(app.pid) if name == cls), None)

    def close(policy):
        settings = config/"app-settings.json"
        settings.write_text(json.dumps({"minimizeToTray": False, "quitPolicy": policy}))
        assert user.PostMessageW(main, 0x10, 0, 0)

    def dialog(choice, remember=False, expected=None):
        hwnd = wait(lambda: find("#32770"))
        controls = wait(lambda: windows(app.pid, hwnd))
        print("Dialog", [text for _, _, text, _ in controls if text], flush=True)
        if expected:
            assert any(expected in text for _, _, text, _ in controls)
        if remember:
            user.SendMessageW(hwnd, 0x400 + 113, 1, 0)  # TDM_CLICK_VERIFICATION
        if choice == 1:
            user.PostMessageW(next(h for h, _, text, _ in controls if text == "OK"), 0xF5, 0, 0)
        else:
            user.PostMessageW(hwnd, 0x400 + 102, choice, 0)  # TDM_CLICK_BUTTON
        wait(lambda: not user.IsWindow(hwnd))
        time.sleep(.3)

    def exited():
        assert app.wait(timeout=70) == 0

    try:
        sp.run([mysqld, "--no-defaults", "--initialize-insecure", f"--basedir={root/'mysql'}",
                f"--datadir={data}"], stdout=log, stderr=log, creationflags=flags, timeout=90, check=True)
        main = start_app()
        close("ask")
        exited()
        print("Idle quit passed", flush=True)
        start_db()
        sql("CREATE DATABASE fixture; CREATE TABLE fixture.t(id INT PRIMARY KEY, val VARBINARY(128)) ENGINE=InnoDB; INSERT INTO fixture.t VALUES (1, RANDOM_BYTES(100)), (2, RANDOM_BYTES(128))")
        snapshot = "SELECT id,HEX(val) FROM fixture.t ORDER BY id"
        before = sql(snapshot)
        assert len(before) > 450
        # Exercise the maintenance path shared with updater shutdown.
        def maintenance():
            return sp.run([program, "--stop-services"], cwd=root, env=env, stdout=log,
                          stderr=log, timeout=90, creationflags=flags).returncode

        client = sp.Popen(cmd, stdin=sp.PIPE, stdout=log, stderr=log, text=True, creationflags=flags)
        client.stdin.write("START TRANSACTION;\nDELETE FROM fixture.t;\nSELECT 1;\n")
        client.stdin.flush()
        wait(lambda: sql("SELECT COUNT(*) FROM information_schema.INNODB_TRX") != "0")
        assert maintenance() == 1 and verified() and client.poll() is None
        client.stdin.write("ROLLBACK;\n")
        client.stdin.close()
        assert client.wait(timeout=15) == 0
        assert maintenance() == 0 and db.wait(timeout=30) == 0
        start_db()
        assert sql(snapshot) == before
        print("Maintenance refused active transaction, clean retry and restart passed", flush=True)
        main = start_app()
        # Invoke the real tray menu command while the main window is hidden.
        (config/"app-settings.json").write_text(json.dumps({"minimizeToTray": True, "quitPolicy":"ask"}))
        user.PostMessageW(main, 0x10, 0, 0)
        wait(lambda: not user.IsWindowVisible(main))
        tray = find("tray_icon_app")
        # Windows can create the popup before its command labels are readable.
        last_open = 0.0

        def last_menu_command():
            nonlocal last_open
            menu = find("#32768")
            if not menu:
                if time.monotonic() - last_open > 2:
                    assert user.PostMessageW(tray, 6002, 0, 0x205)
                    last_open = time.monotonic()
                return None
            handle = user.SendMessageW(menu, 0x1E1, 0, 0)  # MN_GETHMENU
            index = user.GetMenuItemCount(handle) - 1
            label = ctypes.create_unicode_buffer(128)
            # Hide and initial service detection replace the popup. Wait for
            # both changes before recording a command ID from the current menu.
            labels = []
            for pos in range(index + 1):
                user.GetMenuStringW(handle, pos, label, 128, 0x400)
                labels.append(label.value)
            if labels[:1] != ["Open DevStackBox"] or "Stop MySQL" not in labels:
                user.PostMessageW(tray, 0x1F, 0, 0)
                wait(lambda: not find("#32768"))
                return None
            if index >= 0 and user.GetMenuStringW(handle, index, label, 128, 0x400):
                return handle, index, label
            return None

        handle, index, label = wait(last_menu_command)
        assert "Quit DevStackBox" in label.value, label.value
        quit_id = user.GetMenuItemID(handle, index)
        user.PostMessageW(tray, 0x1F, 0, 0)
        wait(lambda: not find("#32768"))
        assert user.PostMessageW(tray, 0x111, quit_id, 0)
        assert user.PostMessageW(tray, 0x111, quit_id, 0)
        dialog(2)
        assert app.poll() is None and verified() and user.IsWindowVisible(main)
        print("Tray Quit, duplicate requests and Cancel passed", flush=True)
        close("ask")
        dialog(102, True)
        exited()
        assert json.loads((config/"app-settings.json").read_text())["quitPolicy"] == "keep"
        assert verified() and sql(snapshot) == before
        print("Cancel, keep and remember passed", flush=True)
        main = start_app()
        assert json.loads((config/"app-settings.json").read_text())["quitPolicy"] == "keep"
        client = sp.Popen(cmd, stdin=sp.PIPE, stdout=log, stderr=log, text=True, creationflags=flags)
        client.stdin.write("START TRANSACTION;\nDELETE FROM fixture.t;\nSELECT 1;\n")
        client.stdin.flush()
        wait(lambda: sql("SELECT COUNT(*) FROM information_schema.INNODB_TRX") != "0")
        close("stop")
        dialog(1, expected="open connections")
        assert verified() and client.poll() is None and app.poll() is None
        client.terminate()  # Only this disposable client. Disconnect rolls back its uncommitted delete.
        client.wait(timeout=10)
        wait(lambda: sql("SELECT COUNT(*) FROM information_schema.INNODB_TRX") == "0")
        assert sql(snapshot) == before
        print("External transaction blocked shutdown and rolled back", flush=True)
        conf = config/"httpd.conf"
        conf.write_text(f"""ServerRoot "{(root/'apache').as_posix()}"
ServerName localhost
Listen 127.0.0.1:{port()}
LoadModule authz_core_module modules/mod_authz_core.so
PidFile "{(logs/'httpd.pid').as_posix()}"
ErrorLog "{(logs/'fixture.log').as_posix()}"
DocumentRoot "{(root/'www').as_posix()}"
<Directory />
Require all denied
</Directory>
""")
        http = sp.Popen([root/"apache/bin/httpd.exe", "-f", conf], cwd=root, creationflags=flags, stdout=log, stderr=log)
        wait(lambda: (logs/"httpd.pid").is_file())
        pid_file = logs/"httpd.pid"
        original = pid_file.read_bytes()
        pid_file.write_text("0")
        close("stop")
        dialog(1, expected="Cannot verify the Apache parent")
        assert http.poll() is None and verified() and sql(snapshot) == before
        pid_file.write_bytes(original)
        print("Unverified Apache identity prevented service shutdown", flush=True)
        close("ask")
        dialog(101, expected="Stop services and quit")
        wait(lambda: app.poll() is not None or find("#32770"), 75)
        if app.poll() is None:
            raise AssertionError(windows(app.pid, find("#32770")))
        exited()
        assert db.wait(timeout=10) == 0 and http.wait(timeout=10) == 0
        start_db()
        assert sql(snapshot) == before and sql("CHECK TABLE fixture.t").endswith("OK")
        print("Apache and MySQL stopped cleanly. Exact committed bytes and CHECK TABLE verified after restart", flush=True)
        main = start_app()
        close("stop")
        exited()
        assert db.wait(timeout=10) == 0
        start_db()
        assert sql(snapshot) == before
        print("MySQL-only automatic stop and second restart passed", flush=True)
        main = start_app()
        tray = find("tray_icon_app")
        def stop_action():
            assert user.PostMessageW(tray, 6002, 0, 0x205)
            menu = wait(lambda: find("#32768"))
            handle = user.SendMessageW(menu, 0x1E1, 0, 0)
            action = None
            for index in range(user.GetMenuItemCount(handle)):
                user.GetMenuStringW(handle, index, label, 128, 0x400)
                if label.value == "Stop MySQL" and not user.GetMenuState(handle, index, 0x400) & 3:
                    action = user.GetMenuItemID(handle, index)
                    break
            user.PostMessageW(tray, 0x1F, 0, 0)
            wait(lambda: not find("#32768"))
            return action
        action = wait(stop_action)
        assert user.PostMessageW(tray, 0x111, action, 0)
        assert db.wait(timeout=60) == 0 and app.poll() is None
        time.sleep(1)
        close("ask")
        exited()
        start_db()
        assert sql(snapshot) == before and sql("CHECK TABLE fixture.t").endswith("OK")
        print("Tray Stop MySQL, restart and committed bytes passed", flush=True)
    finally:
        if client and client.poll() is None:
            client.terminate()
            client.wait()
        if app and app.poll() is None:
            app.terminate()
            app.wait()
        if http and http.poll() is None:
            sp.run(["taskkill.exe", "/PID", str(http.pid), "/T", "/F"], creationflags=flags)
        if db and db.poll() is None:
            if not verified():
                raise RuntimeError(f"Check disposable server at {root}")
            sp.run([root/"mysql/bin/mysqladmin.exe", *args, "shutdown"], check=True, timeout=60, creationflags=flags)
            db.wait(timeout=30)
        log.close()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runtimes", type=Path, default=repo)
    parser.add_argument("--program", type=Path, default=repo/"src-tauri/target/release/devstackbox.exe")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory(prefix="dsb-quit-", ignore_cleanup_errors=True) as folder:
        run(Path(folder), args.runtimes.resolve(strict=True), args.program.resolve(strict=True))
