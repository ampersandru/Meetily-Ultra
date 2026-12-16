"""Ephemeral Docker auth smoke: no user data, production credentials or models."""
import json
import pathlib
import secrets
import subprocess
import tempfile
import time
import urllib.request
import uuid


def run(*args):
    return subprocess.check_output(args, text=True).strip()


def request(base, path, body=None, token=None):
    headers = {"Content-Type": "application/json"}
    if token:
        headers["Authorization"] = "Bearer " + token
    req = urllib.request.Request(base + path, data=json.dumps(body).encode() if body else None, headers=headers)
    with urllib.request.urlopen(req, timeout=10) as response:
        return json.load(response)


name = "meetily-auth-smoke-" + uuid.uuid4().hex
volume = name + "-data"
with tempfile.TemporaryDirectory() as directory:
    secret = secrets.token_urlsafe(32)
    password_file = pathlib.Path(directory) / "admin-password.txt"
    password_file.write_text(secret, encoding="utf-8")
    password_file.chmod(0o644)  # Synthetic disposable secret must be readable by container UID 10001.
    run("docker", "build", "-f", "server/Dockerfile", "-t", name, ".")
    try:
        run("docker", "run", "-d", "--name", name, "--read-only", "-p", "127.0.0.1::8179",
            "-v", volume + ":/data", "--mount", "type=bind,source=" + str(password_file) + ",target=/run/admin-password,readonly",
            "-e", "MEETILY_ADMIN_USERNAME=admin", "-e", "MEETILY_ADMIN_PASSWORD_FILE=/run/admin-password", name)
        port = run("docker", "port", name, "8179/tcp").split(":")[-1]
        base = "http://127.0.0.1:" + port
        for attempt in range(60):
            try:
                request(base, "/healthz")
                break
            except (OSError, ValueError):
                if attempt == 59:
                    raise
                time.sleep(0.5)
        session = request(base, "/api/v1/session", {"username": "admin", "password": secret})
        token = session["token"]
        request(base, "/api/v1/users", {"username": "alice", "password": secrets.token_urlsafe(24), "role": "member"}, token)
        run("docker", "restart", name)
        # Docker may allocate a different ephemeral host port after a restart.
        port = run("docker", "port", name, "8179/tcp").split(":")[-1]
        base = "http://127.0.0.1:" + port
        for attempt in range(60):
            try:
                users = request(base, "/api/v1/users", token=token)
                break
            except (OSError, ValueError):
                if attempt == 59:
                    raise
                time.sleep(0.5)
        assert {user["username"] for user in users} == {"admin", "alice"}
        print("Container startup, login, account creation and restart persistence passed.")
    finally:
        subprocess.run(["docker", "rm", "-f", name], check=False, stdout=subprocess.DEVNULL)
        subprocess.run(["docker", "volume", "rm", volume], check=False, stdout=subprocess.DEVNULL)
        subprocess.run(["docker", "image", "rm", name], check=False, stdout=subprocess.DEVNULL)
