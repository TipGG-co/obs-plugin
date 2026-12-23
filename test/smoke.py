#!/usr/bin/env python3
"""Runs the plugin inside a real OBS against a mock TipGG, clicking the panel's buttons through its own address.

    ./package.sh && python3 test/smoke.py [--keep]    --keep leaves OBS open until you press Enter

macOS: OBS in /Applications, with a throwaway home, so your scenes and settings are not touched.
Windows: OBS in Program Files and the plugin installed by its installer. OBS cannot be given another home there,
so this only runs for a user who has never opened OBS, such as on a build machine.
"""
import base64
import glob
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import urllib.error
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

WINDOWS = sys.platform == "win32"
OBS = r"C:\Program Files\obs-studio\bin\64bit\obs64.exe" if WINDOWS else "/Applications/OBS.app/Contents/MacOS/OBS"
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
TOKEN = "sgd_device-token-1"
mock = {"approved": False, "revoked": False, "alert": "ovt_first", "pages": [], "sockets": [], "agents": []}


class TipGG(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *_):
        pass

    def answer(self, status, body=None, kind="application/json"):
        raw = b"" if body is None else body.encode() if isinstance(body, str) else json.dumps(body).encode()
        self.send_response(status)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)

    def fail(self, status, code):
        self.answer(status, {"error": {"code": code, "message": "", "requestId": "req_1"}})

    def signed_in(self):
        ok = self.headers.get("X-StreamGG-Token") == TOKEN and not mock["revoked"]
        if not ok:
            self.fail(401, "UNAUTHENTICATED")
        return ok

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers.get("Content-Length", 0))) or b"{}")
        if self.path == "/api/streamgg/pairings":
            mock["agents"].append(body["deviceName"])
            mock.update(approved=False, revoked=False)
            self.answer(201, {"data": {"deviceCode": "dc_secret", "userCode": "ABCD-EFGH", "interval": 1,
                                       "verificationUrl": "https://elsewhere.example/link?code=ABCD-EFGH",
                                       "expiresAt": "2030-01-01T00:00:00Z"}})
        elif self.path == "/api/streamgg/pairings/token" and body.get("deviceCode") == "dc_secret":
            done = mock["approved"]
            self.answer(200, {"data": {"status": "approved" if done else "pending", "token": TOKEN if done else None}})
        else:
            self.fail(404, "NOT_FOUND")

    def do_DELETE(self):
        if self.signed_in():
            mock["revoked"] = True
            self.answer(204)

    def do_GET(self):
        frame = lambda w, h: {"width": w, "height": h}
        if self.path == "/studio":
            self.realtime()
        elif self.path == "/api/streamgg/me":
            if self.signed_in():
                self.answer(200, {"data": {"device": {}, "connections": [],
                                           "profile": {"username": "kiko", "displayName": "Kiko <b>Senja</b>"}}})
        elif self.path == "/api/streamgg/widgets":
            if self.signed_in():
                self.answer(200, {"data": [
                    {"id": "wgt_alert", "kind": "tip_alert", "overlayToken": mock["alert"], "frame": frame(560, 300)},
                    {"id": "wgt_goal", "kind": "tip_goal", "overlayToken": "ovt_goal-_9", "frame": frame(480, 120)},
                    {"id": "wgt_board", "kind": "leaderboard", "overlayToken": None, "frame": frame(400, 500)},
                    {"id": "wgt_qr", "kind": "qr", "overlayToken": "ovt_qr", "frame": frame(300, 300)}]})
        else:
            mock["pages"].append(self.path)
            self.answer(200, "<!doctype html><title>overlay</title>", "text/html")

    def realtime(self):
        if not self.signed_in():
            return
        accept = hashlib.sha1((self.headers["Sec-WebSocket-Key"] + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11").encode()).digest()
        self.send_response(101)
        self.send_header("Upgrade", "websocket")
        self.send_header("Connection", "Upgrade")
        self.send_header("Sec-WebSocket-Accept", base64.b64encode(accept).decode())
        self.end_headers()
        mock["sockets"].append(self.wfile)
        while self.rfile.read(1):  # what the plugin sends is not looked at
            pass
        self.close_connection = True


def send(kind, number, data):
    """Sends one realtime event to the plugin."""
    raw = json.dumps({"id": f"evt_{number:026d}", "type": kind, "version": 1,
                      "occurredAt": "2026-12-24T12:34:00Z", "data": data}).encode()
    size = bytes([len(raw)]) if len(raw) < 126 else bytes([126]) + len(raw).to_bytes(2, "big")
    mock["sockets"][-1].write(b"\x81" + size + raw)
    mock["sockets"][-1].flush()


def wait(what, look, seconds=40):
    end = time.time() + seconds
    while time.time() < end:
        try:
            if value := look():
                return value
        except (OSError, AttributeError):
            pass
        time.sleep(0.25)
    raise AssertionError(f"timed out waiting for {what}")


def quit_obs(obs):
    """Quits OBS the way a user does, so it saves."""
    if WINDOWS:  # terminate() would kill it
        subprocess.run(["taskkill", "/PID", str(obs.pid)], check=True)
    else:
        obs.terminate()
    obs.wait(30)


def main():
    server = ThreadingHTTPServer(("127.0.0.1", 0), TipGG)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    origin = f"http://127.0.0.1:{server.server_port}"

    if WINDOWS:
        base = os.environ["APPDATA"].replace("\\", "/")
        home = config = f"{base}/obs-studio"
        assert not os.path.exists(config), f"{config} exists; this test would overwrite your OBS settings"
    else:
        home = tempfile.mkdtemp(prefix="tipgg-obs-")
        base = f"{home}/Library/Application Support"
        config = f"{base}/obs-studio"
        shutil.copytree(f"{ROOT}/target/tipgg.plugin", f"{config}/plugins/tipgg.plugin")
    os.makedirs(f"{config}/basic/scenes")
    with open(f"{config}/global.ini", "w") as f:
        f.write(f"[General]\nEnableAutoUpdates=false\nMacOSPermissionsDialogLastShown=1\nLastVersion=553648131\n"
                f"[Locations]\nConfiguration={base}\nSceneCollections={base}\nProfiles={base}\nPluginManagerSettings={base}\n")
    with open(f"{config}/user.ini", "w") as f:
        f.write("[General]\nFirstRun=true\nConfirmOnExit=false\n[Basic]\nSceneCollection=Smoke\nSceneCollectionFile=Smoke.json\n"
                '[BasicWindow]\nExtraBrowserDocks=[{"title":"Mine","url":"about:blank","uuid":"1"}]\n')
    with open(f"{config}/basic/scenes/Smoke.json", "w") as f:
        json.dump({"name": "Smoke", "current_scene": "Scene", "current_program_scene": "Scene", "scene_order": [{"name": "Scene"}],
                   "sources": [{"id": "scene", "versioned_id": "scene", "name": "Scene", "settings": {"items": []}}]}, f)
    env = {**os.environ, "CFFIXED_USER_HOME": home, "TIPGG_API_URL": origin, "TIPGG_OVERLAY_URL": origin}
    command = [OBS, "--multi", "--collection", "Smoke", "--disable-updater", "--disable-missing-files-check", "--disable-shutdown-check"]
    launch = lambda: subprocess.Popen(command, env=env, cwd=os.path.dirname(OBS), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    obs = launch()
    passed = False
    log = lambda: "".join(open(p, errors="replace").read() for p in sorted(glob.glob(f"{config}/logs/*.txt")))
    try:
        ini = lambda: open(f"{config}/user.ini").read()
        address, key = wait("the panel's address", lambda: re.search(r'(http://127\.0\.0\.1:\d+)/#(\w+)', ini())).groups()

        def ask(path, body=None, key=None):
            key = panel_key() if key is None else key
            data = None if body is None else json.dumps(body).encode()
            with urllib.request.urlopen(urllib.request.Request(address + path, data, {"X-TipGG-Key": key}), timeout=20) as r:
                return r.read().decode()

        panel_key = lambda: key
        state = lambda: json.loads(ask("/state"))
        click = lambda action, id=None: json.loads(ask("/do", {"do": action, "id": id}))
        places = lambda s: {w["id"]: w["place"] for w in s["widgets"] or []}

        # The panel is served; nothing is told or done without the key.
        assert "<title>TipGG</title>" in ask("/", key="")
        for path, body in [("/state", None), ("/do", {"do": "connect"})]:
            try:
                ask(path, body, key="wrong")
                raise AssertionError(f"{path} answered without the key")
            except urllib.error.HTTPError as error:
                assert error.code == 403, error
        assert not state()["signedIn"]
        time.sleep(4)  # the session starts once OBS has finished loading

        # Pair: the code shows, and the panel goes on by itself once TipGG approves.
        assert click("connect")["code"] == "ABCD-EFGH"
        assert mock["agents"][0].startswith("OBS Studio ("), mock["agents"]
        time.sleep(1.5)
        assert not state()["signedIn"], "signed in before the approval"
        mock["approved"] = True
        ready = wait("the account", lambda: (s := state())["online"] and s["account"] and s)
        assert ready["account"] == "Kiko <b>Senja</b> (@kiko)" and ready["code"] is None, ready
        assert places(ready) == {"wgt_alert": "absent", "wgt_goal": "absent", "wgt_board": "no_link", "wgt_qr": "absent"}, ready

        # A tip arrives live, once.
        tip = {"displayName": "Bima", "amount": {"amount": 50000, "currency": "IDR"}, "message": "Semangat <script>!"}
        send("tip.confirmed", 1, tip)
        send("tip.confirmed", 1, tip)
        tips = wait("the tip", lambda: state()["tips"])
        assert len(tips) == 1 and tips[0]["name"] == "Bima" and tips[0]["amount"] == 50000, tips

        # Add one, then all; the page really loads in OBS's browser.
        assert places(click("add", "wgt_goal"))["wgt_goal"] == "visible"
        assert places(click("add_all")) == {"wgt_alert": "visible", "wgt_goal": "visible", "wgt_board": "no_link", "wgt_qr": "visible"}
        click("add_all")
        wait("the alert's page", lambda: "/alert?token=ovt_first&frame=widget" in mock["pages"])
        assert places(click("hide", "wgt_alert"))["wgt_alert"] == "hidden"
        assert places(click("show", "wgt_alert"))["wgt_alert"] == "visible"
        loads = mock["pages"].count("/qr?token=ovt_qr&frame=widget")
        click("reload", "wgt_qr")
        wait("the reload", lambda: mock["pages"].count("/qr?token=ovt_qr&frame=widget") > loads)

        # The alert's link is replaced on TipGG: the source follows without a click.
        mock["alert"] = "ovt_second"
        send("token.revoked", 2, {})
        wait("the new link", lambda: "/alert?token=ovt_second&frame=widget" in mock["pages"])

        if "--keep" in sys.argv:
            send("tip.confirmed", 3, {"displayName": "Nadia", "amount": {"amount": 1250, "currency": "USD"}, "message": ""})
            print(f"panel: {address}/#{key}\nhome: {home}", flush=True)
            input("OBS stays open. Press Enter to finish. ")

        # OBS restarts: still signed in, on a new address and key, with one TipGG dock.
        quit_obs(obs)
        old = (address, key)
        obs = launch()
        address, key = wait("the new address", lambda: (m := re.search(r'(http://127\.0\.0\.1:\d+)/#(\w+)', ini())) and m.groups() != old and m.groups())
        again = wait("the account after a restart", lambda: (s := json.loads(ask("/state")))["online"] and s)
        assert again["account"] == "Kiko <b>Senja</b> (@kiko)" and again["scene"] == "Scene", again
        assert places(again)["wgt_alert"] == "visible", again

        # Revoked on TipGG: signed out, token forgotten, sources kept.
        assert f"DeviceToken={TOKEN}" in ini()
        mock["revoked"] = True
        assert click("add_all")["notice"] == "revoked" and not state()["signedIn"]
        assert "DeviceToken" not in ini()

        # Quit OBS the normal way and look at what it saved.
        quit_obs(obs)
        assert TOKEN not in log(), "the device token is in the OBS log"
        docks = json.loads(re.search(r"ExtraBrowserDocks=(.*)", ini()).group(1).replace('\\\\', '\\'))
        assert [d["title"] for d in docks] == ["Mine", "TipGG"], docks
        saved = json.load(open(f"{config}/basic/scenes/Smoke.json"))
        assert TOKEN not in json.dumps(saved), "the device token is in the scene collection"
        sources = {s["name"]: s["settings"] for s in saved["sources"] if s["id"] == "browser_source"}
        if sources:  # OBS saves the scenes when it quits cleanly
            assert sorted(sources) == ["TipGG QR", "TipGG Tip Alert", "TipGG Tip Goal"], sources
            assert sources["TipGG Tip Alert"]["width"] == 560 and "ovt_second" in sources["TipGG Tip Alert"]["url"], sources
        passed = True
        print("smoke: PASS" + ("" if sources else " (OBS did not save its scenes, so the saved file was not checked)"))
    finally:
        if obs.poll() is None:
            obs.kill()
        if passed:
            for _ in range(20):  # OBS's browser helpers outlive it by a moment and still write here
                shutil.rmtree(home, ignore_errors=True)
                time.sleep(0.5)
                if not os.path.exists(home):
                    break
        else:
            print(log()[-12000:])
            print(f"smoke: FAIL; OBS's home is kept in {home}")


if __name__ == "__main__":
    main()
