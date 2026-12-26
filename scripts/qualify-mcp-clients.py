"""Exercise local MCP discovery with real clients, no model requests or grants."""
import json
import os
from pathlib import Path
import queue
import shutil
import subprocess
import sys
import tempfile
import threading
import time
from contextlib import contextmanager

HOST = Path(__file__).resolve().parents[1] / "src-tauri/target/debug/examples/mcp_qualification.exe"
TOOLS = {"request_local_action", "get_stack_status", "list_projects", "list_php_runtimes",
         "get_project_health", "get_project_environment_report"}


def finish(proc):
    proc.stdin.close()
    try:
        proc.wait(timeout=5)
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.wait()


def discover_codex(root, env, server):
    home = Path(env["CODEX_HOME"])
    home.mkdir()
    (home / "config.toml").write_text(
        f'[projects.{json.dumps(str(root))}]\ntrust_level="trusted"\n'
        '[mcp_servers.devstackbox]\n'
        + "".join(f"{k} = {json.dumps(v)}\n" for k, v in server.items()), encoding="utf8")
    client = subprocess.Popen([shutil.which("codex.exe"), "app-server"], cwd=root, env=env,
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                              stderr=subprocess.DEVNULL, text=True, encoding="utf8")
    responses = queue.Queue()
    threading.Thread(target=lambda: [responses.put(line) for line in client.stdout], daemon=True).start()

    def request(method, number=None, **params):
        msg = {"method": method, "params": params}
        if number is not None:
            msg["id"] = number
        print(json.dumps(msg), file=client.stdin, flush=True)
        if number is not None:
            for _ in range(100):
                reply = json.loads(responses.get(timeout=30))
                if reply.get("id") == number:
                    if "error" in reply:
                        raise RuntimeError(f"{method} failed with {reply['error']['code']}")
                    return reply["result"]
            raise RuntimeError("Missing response")

    try:
        request("initialize", 1, clientInfo={"name": "dsbqa", "title": "Test", "version": "1.0"},
                capabilities={"experimentalApi": True})
        request("initialized")
        data = request("mcpServerStatus/list", 2)["data"]
        tools = next(item["tools"] for item in data if item["name"] == "devstackbox")
        if set(tools) != TOOLS:
            raise RuntimeError(f"Unexpected tool count {len(tools)}")
        print("Codex discovered five read tools and the attended request tool")
    finally:
        finish(client)


def discover_claude(root, env, server):
    home = Path(env["CLAUDE_CONFIG_DIR"])
    home.mkdir()
    config = {"projects": {p: {"hasTrustDialogAccepted": True} for p in (str(root), root.as_posix())},
              "mcpServers": {"devstackbox": server}}
    (home / ".claude.json").write_text(json.dumps(config), encoding="utf8")
    result = subprocess.run([shutil.which("claude.exe"), "mcp", "list"], cwd=root, env=env,
                            capture_output=True, timeout=35, text=True, encoding="utf8")
    if result.returncode or not any("devstackbox:" in line and "Connected" in line
                                    for line in result.stdout.splitlines()):
        raise RuntimeError("Claude Code did not report a connected server")
    print("Claude Code reported Connected")


@contextmanager
def workspace():
    tmp = tempfile.TemporaryDirectory(prefix="dsb-client-")
    try:
        yield tmp.name
    finally:
        # Windows may briefly retain client database handles after process exit.
        for attempt in range(61):
            try:
                tmp.cleanup()
                break
            except PermissionError:
                if attempt == 60:
                    raise
                time.sleep(0.5)


if __name__ == "__main__":
    with workspace() as tmp:
        root = Path(tmp)
        (root / "qualification.marker").touch()
        env = {k: v for k, v in os.environ.items()
               if not k.upper().startswith(("CLAUDE", "ANTHROPIC", "CODEX", "OPENAI"))}
        env.update(DEVSTACKBOX_DATA_DIR=tmp, CLAUDE_CONFIG_DIR=str(root / "claude"),
                   CODEX_HOME=str(root / "codex"), CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC="1")
        if len(sys.argv) == 3 and sys.argv[1] == "--paired":
            discover = {"codex": discover_codex, "claude": discover_claude}[sys.argv[2]]
            discover(root, env, json.load(sys.stdin))
            sys.exit(0)
        host = subprocess.Popen([HOST], cwd=root, env=env, text=True, encoding="utf8",
                                stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        try:
            for discover in (discover_codex, discover_claude):
                discover(root, env, json.loads(host.stdout.readline())["mcpServers"]["devstackbox"])
        finally:
            finish(host)
