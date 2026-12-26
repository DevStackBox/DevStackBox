"""Exercise reviewed Windows PHP archives and Composer outside the installed stack."""
import hashlib, json, os, pathlib, subprocess, tempfile, zipfile
import http.client, socket, time, argparse


def check_apache(folder, runtimes, env):
    www = folder / "public"
    www.mkdir()
    (www / "probe.php").write_text("<?php echo json_encode([PHP_VERSION, PHP_SAPI, realpath(php_ini_loaded_file()), get_loaded_extensions(), (bool)tmpfile()]);")
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    conf = folder / "httpd.conf"
    modules = ["authz_core", "authz_host", "alias", "actions", "cgi", "env", "mime"]
    lines = [f'LoadModule {m}_module modules/mod_{m}.so' for m in modules]
    hosts = []
    for branch, runtime in runtimes.items():
        selection = "" if branch == "inherited" else f'SetEnv PHPRC "{runtime.as_posix()}/php.ini"'
        hosts.append(f"""
<VirtualHost 127.0.0.1:{port}>
ServerName php-{branch}.test
DocumentRoot "{www.as_posix()}"
ScriptAlias /php/php-cgi.exe "{runtime.as_posix()}/php-cgi.exe"
<Directory "{runtime.as_posix()}">
    <Files "php-cgi.exe">
        Require local
    </Files>
</Directory>
Action php-script /php/php-cgi.exe
AddHandler php-script .php
{selection}
</VirtualHost>
""")
    conf.write_text("\n".join(lines) + f"""
ServerName localhost
SetEnv PHPRC "{runtimes['inherited'].as_posix()}/php.ini"
Listen 127.0.0.1:{port}
PidFile "{folder.as_posix()}/probe.pid"
ErrorLog "{folder.as_posix()}/probe.log"
DocumentRoot "{www.as_posix()}"
<Directory />
    Require all denied
</Directory>
<Directory "{www.as_posix()}">
    Require local
</Directory>
""" + "".join(hosts))
    process = subprocess.Popen([apache / "bin/httpd.exe", "-X", "-d", apache, "-f", conf],
                               env=env, cwd=folder, creationflags=subprocess.CREATE_NO_WINDOW)
    try:
        for branch in [*runtimes, *reversed(runtimes)]:
            for _ in range(100):
                if process.poll() is not None:
                    raise RuntimeError("Apache probe exited during startup")
                client = http.client.HTTPConnection("127.0.0.1", port, timeout=5)
                try:
                    client.request("GET", "/probe.php", headers={"Host": f"php-{branch}.test"})
                    response = client.getresponse()
                    if response.status != 200:
                        raise RuntimeError(f"Apache HTTP {response.status}: " + (folder / "probe.log").read_text()[-700:])
                    web = json.loads(response.read(65536))
                    if (web[:2] != [versions[branch], "cgi-fcgi"]
                            or pathlib.Path(web[2]).resolve() != (runtimes[branch]/"php.ini").resolve()
                            or not web[4] or set(extensions)-set(map(str.lower,web[3]))):
                        raise RuntimeError(web)
                    print(branch, web[0], "Apache CGI verified", flush=True)
                    break
                except ConnectionRefusedError:
                    time.sleep(.05)
                finally:
                    client.close()
            else:
                raise RuntimeError("Apache probe did not start")
    finally:
        if process.poll() is None:
            process.terminate()
        process.wait(timeout=10)


repo = pathlib.Path(__file__).resolve().parents[1]
rules = json.loads((repo / "config/runtime-policy.json").read_text())
phar = repo / "tools/composer/composer.phar"
if hashlib.sha256(phar.read_bytes()).hexdigest() != "564e8ef1c09f08d3e3244b652e61379ee5153a8ea014debce0490ac9f81ec8de":
    raise ValueError("Unexpected Composer build")
extensions = "mysqli pdo_mysql pdo_sqlite sqlite3 mbstring openssl curl gd zip intl fileinfo exif sockets sodium".split()
parser = argparse.ArgumentParser()
parser.add_argument("--apache", type=pathlib.Path, default=repo / "apache")
apache = parser.parse_args().apache.resolve(strict=True)
runtimes, versions = {}, {}
with tempfile.TemporaryDirectory(prefix="dsb PHP ") as work:
    for rule in rules["phpBranches"]:
        branch = rule["branch"]
        name = f"php-{rule['candidate']}-Win32-{rule['toolset']}-x64.zip"
        folder = pathlib.Path(work) / branch
        folder.mkdir()
        archive = folder / name
        subprocess.run(["curl.exe", "--fail", "--silent", "--show-error", "--max-time", "90",
                        "--max-filesize", "268435456", "--retry", "2", "-o", archive,
                        "https://downloads.php.net/~windows/releases/" + name], check=True)
        with archive.open("rb") as src:
            if hashlib.file_digest(src, "sha256").hexdigest() != rule["sha256"]:
                raise ValueError("PHP archive checksum mismatch")
        with zipfile.ZipFile(archive) as package:
            package.extractall(folder)
        ini = folder / "php.ini"
        ini.write_text(f'extension_dir="{folder.as_posix()}/ext"\nsys_temp_dir="{folder.as_posix()}"\n'  + "".join("extension="+e+"\n" for e in extensions))
        env = {k: os.environ[k] for k in ("SystemRoot", "TEMP", "TMP", "COMSPEC")}
        env.update(PATH=str(folder)+";"+env["SystemRoot"]+"\\System32", PHPRC=str(ini),
                   COMPOSER_HOME=str(folder/"home"), COMPOSER_DISABLE_NETWORK="1")
        def run(*args):
            result = subprocess.run([folder / "php.exe", "-c", ini, *args], env=env, cwd=work,
                                    capture_output=True, check=True, timeout=30)
            if result.stderr and not (args[0] == phar and result.stderr.startswith(b"PHP version ")):
                raise RuntimeError(result.stderr.decode(errors="replace"))
            return result.stdout.decode().strip()
        if run("-r", "echo realpath(php_ini_loaded_file());").lower() != str(ini).lower():
            raise RuntimeError("PHP did not load the selected INI")
        data = json.loads(run("-r", "echo json_encode([PHP_VERSION, PHP_ZTS, PHP_INT_SIZE, get_loaded_extensions(), (bool)tmpfile()]);"))
        if data[:3] != [rule["candidate"], 1, 8] or not data[4] or set(extensions)-set(map(str.lower,data[3])):
            raise RuntimeError(data)
        version = run(phar,"--no-plugins","--no-scripts","--version","--no-ansi")
        if "Composer version 2.11.4 " not in version:
            raise RuntimeError(version)
        runtimes[branch] = folder
        versions[branch] = data[0]
        print(name, "CLI, extensions, tmpfile and Composer verified", flush=True)
    default = rules["defaultPhpBranch"]
    runtimes["inherited"] = runtimes[default]
    versions["inherited"] = versions[default]
    env.pop("PHPRC")
    env["PATH"] = env["SystemRoot"] + "\\System32"
    check_apache(pathlib.Path(work), runtimes, env)
