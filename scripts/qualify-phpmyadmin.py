"""Exercise the packaged login, token handling and navigation on disposable loopback services."""
from http.cookiejar import CookieJar
import os
import json
import re
import secrets
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.parse
import urllib.request
from html.parser import HTMLParser
from pathlib import Path


def port():
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


class Fields(HTMLParser):
    def __init__(self):
        super().__init__()
        self.values = {}

    def handle_starttag(self, tag, attrs):
        item = dict(attrs)
        if tag == "input" and item.get("type") == "hidden" and "name" in item:
            self.values[item["name"]] = item.get("value", "")


def check(base, tmp):
    php = base / "php/8.3"
    mysql = base / "mysql/bin"
    web = tmp / "phpmyadmin"
    shutil.copytree(base / "phpmyadmin", web)
    data = tmp / "data"
    sql_port = port()
    secret = secrets.token_hex(20)
    shutdown_key = secrets.token_hex(20)
    init = tmp / "init.sql"
    schema = (web / "sql/create_tables.sql").read_text(encoding="utf8")
    tables = ["central_columns", "designer_settings", "userconfig"]
    storage = ""
    for table in tables:
        name = "pma__" + table
        definition = schema.split("CREATE TABLE IF NOT EXISTS " + chr(96) + name + chr(96), 1)[1].split(";", 1)[0]
        storage += f"CREATE TABLE preview_meta.{name} " + re.sub(r"\s+", " ", definition) + ";\n"
    init.write_text(
        "CREATE DATABASE preview_meta;\n" + storage +
        "CREATE DATABASE preview_test;\n"
        "CREATE TABLE preview_test.sample (id INT PRIMARY KEY);\n"
        f"CREATE USER 'viewer'@'localhost' IDENTIFIED BY '{secret}';\n"
        "GRANT SELECT, SHOW VIEW, INSERT ON preview_test.* TO 'viewer'@'localhost';\n"
        "GRANT SELECT, INSERT, UPDATE ON preview_meta.* TO 'viewer'@'localhost';\n"
        f"CREATE USER 'fixture_stop'@'localhost' IDENTIFIED BY '{shutdown_key}';\n"
        "GRANT SHUTDOWN ON *.* TO 'fixture_stop'@'localhost';\n",
        encoding="ascii",
    )
    with (web / "config.inc.php").open("a", encoding="utf8") as config:
        config.write(f"\n$cfg['Servers'][1]['port'] = {sql_port};\n")
        config.write("$cfg['Servers'][1]['pmadb'] = 'preview_meta';\n")
        for table in tables:
            config.write(f"$cfg['Servers'][1]['{table}'] = 'pma__{table}';\n")
    server = [mysql / "mysqld.exe", "--no-defaults", f"--basedir={mysql.parent}", f"--datadir={data}"]
    subprocess.run(server + ["--initialize"], check=True, timeout=120, cwd=tmp)
    db = subprocess.Popen(server + ["--no-monitor", "--bind-address=127.0.0.1", "--mysqlx=0",
                          f"--port={sql_port}", f"--init-file={init}"], cwd=tmp)
    http = None
    client = [mysql / "mysql.exe", "--no-defaults", "--protocol=TCP", "-h127.0.0.1",
              f"-P{sql_port}", "-uviewer", "-NB", "-e", "SELECT COUNT(*) FROM preview_test.sample"]
    try:
        for _ in range(120):
            assert db.poll() is None
            result = subprocess.run(client, env={**os.environ, "MYSQL_PWD": secret},
                                    capture_output=True, timeout=5)
            if result.returncode == 0 and result.stdout.strip() == b"0":
                break
            time.sleep(0.25)
        else:
            raise RuntimeError("Disposable database unavailable")
        init.unlink()
        addr = f"127.0.0.1:{port()}"
        cmd = [php / "php.exe", "-n", "-d", f"extension_dir={php / 'ext'}",
               "-d", f"session.save_path={tmp}"]
        for ext in ["mysqli", "mbstring", "openssl", "sodium", "zip"]:
            cmd.extend(["-d", f"extension={ext}"])
        http = subprocess.Popen(cmd + ["-S", addr, "-t", web], cwd=web, stderr=subprocess.DEVNULL)
        time.sleep(1)
        assert http.poll() is None
        url = "http://" + addr + "/index.php?route=/"
        browser = urllib.request.build_opener(urllib.request.ProxyHandler({}),
                                              urllib.request.HTTPCookieProcessor(CookieJar()))

        def visit(route="", fields=None):
            body = urllib.parse.urlencode(fields).encode() if fields is not None else None
            with browser.open(url + route, data=body, timeout=20) as response:
                return response.read().decode()

        form = Fields()
        form.feed(visit())
        assert form.values["token"]
        for fields in [{}, {"ajax_request": "true"}]:
            try:
                visit(fields=fields)
            except urllib.error.HTTPError as error:
                assert error.code == 403 and b"Invalid session token" in error.read()
            else:
                raise AssertionError("Expected token rejection")
        print("PASS session token checks")
        page = visit(fields={**form.values, "server": "1", "pma_username": "viewer", "pma_password": secret})
        assert 'id="login_form"' not in page and "logout" in page.lower(), "Login failed"
        print("PASS cookie login")
        for route in ["database/structure", "database/export", "database/import"]:
            page = visit(route + "&db=preview_test&server=1")
            assert "preview_test" in page and 'id="login_form"' not in page and "Fatal error" not in page
            print("PASS", route)
        fields = Fields()
        fields.feed(page)
        common = {"token": fields.values["token"], "server": "1", "db": "preview_test"}
        boundary = secrets.token_hex(20)
        parts = []
        for key, value in {**common, "format": "sql", "import_type": "database",
                           "charset_of_file": "utf-8", "sql_compatibility": "NONE"}.items():
            parts.append(f'--{boundary}\r\nContent-Disposition: form-data; name="{key}"\r\n\r\n{value}\r\n')
        parts.append(f'--{boundary}\r\nContent-Disposition: form-data; name="import_file"; '
                     'filename="fixture.sql"\r\nContent-Type: application/sql\r\n\r\n'
                     'INSERT INTO sample VALUES (17392);\r\n')
        parts.append(f"--{boundary}--\r\n")
        upload = urllib.request.Request(url + "import", "".join(parts).encode(),
                                        {"Content-Type": f"multipart/form-data; boundary={boundary}"})
        with browser.open(upload, timeout=20) as response:
            assert response.status == 200
        count = subprocess.check_output(client, env={**os.environ, "MYSQL_PWD": secret}, timeout=10)
        assert count.strip() == b"1", "Expected one imported row"
        print("PASS SQL file import")
        dump = visit("export", {**common, "what": "sql", "export_type": "database",
                     "table_select[]": "sample", "table_data[]": "sample", "table_structure[]": "sample",
                     "output_format": "sendit", "quick_or_custom": "quick", "sql_type": "INSERT",
                     "sql_structure_or_data": "structure_and_data", "compression": "none",
                     "filename_template": "preview_test", "charset_of_file": "utf-8"})
        assert "INSERT INTO" in dump and "17392" in dump and "sample" in dump, "Expected SQL export"
        print("PASS SQL export with imported row")
        def stored(query):
            return subprocess.check_output(client[:-1] + [query], env={**os.environ, "MYSQL_PWD": secret},
                                           timeout=10).decode().strip()

        ajax = {**common, "ajax_request": "true"}
        for value in ["Overview", "Editor's view"]:
            visit("database/designer", {**ajax, "operation": "save_setting_value",
                                       "index": "page", "value": value})
            settings = stored("SELECT settings_data FROM preview_meta.pma__designer_settings")
            assert settings and json.loads(settings)["page"] == value, "Designer settings mismatch"
        print("PASS Designer insert and update")
        for operation, attribute in [("add_new_column", "UNSIGNED"), ("edit_save", "UNSIGNED ZEROFILL")]:
            visit("database/central-columns", {**ajax, operation: "1", "col_name": "quantity",
                  "orig_col_name": "quantity", "col_type": "INT", "col_length": "10", "col_isNull": "0",
                  "col_attribute": attribute, "col_extra": "", "col_default": "0",
                  "col_default_sel": "USER_DEFINED", "collation": ""})
            extra = stored("SELECT col_extra FROM preview_meta.pma__central_columns WHERE col_name='quantity'")
            assert extra == "," + attribute, "Central column mismatch during " + operation
        print("PASS central column insert and update")
        preferences = visit("preferences/two-factor&server=1")
        assert "2fa_configure" in preferences, "Two-factor setup form missing"
        for key, expected in [("NavigationWidth", True), ("Console/Height", True), ("Other", False)]:
            result = json.loads(visit("config/set", {**ajax, "key": key, "value": "270"}))
            assert result["success"] is expected, key
        print("PASS two-factor setup page and preference controls")
    finally:
        try:
            if http and http.poll() is None:
                http.terminate()
                http.wait(timeout=30)
            if db.poll() is None:
                subprocess.run([mysql / "mysqladmin.exe", "--no-defaults", "--protocol=TCP",
                                "-h127.0.0.1", f"-P{sql_port}", "-ufixture_stop", "shutdown"],
                               env={**os.environ, "MYSQL_PWD": shutdown_key}, timeout=45, check=True)
                assert db.wait(timeout=30) == 0
                print("PASS graceful fixture shutdown")
        finally:
            if db.poll() is None:
                db.terminate()
                db.wait(timeout=30)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="dsb-pma-") as folder:
        check(Path(sys.argv[1]).resolve(), Path(folder))
