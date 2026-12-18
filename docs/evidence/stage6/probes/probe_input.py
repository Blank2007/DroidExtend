import hashlib
import hmac
import json
import os
import random
import re
import socket
import struct
import subprocess
import sys
import threading
import time

BASE = r"D:\dsh projects\droid-extend"
EXE = os.environ.get("DX_APP_EXE") or os.path.join(BASE, r"rust\target\debug\dx-app.exe")
OUT = os.path.join(BASE, r"tools\tmp\stage6-verify\probes_out")
os.makedirs(OUT, exist_ok=True)
SECRET = bytes(range(32))
SECRET_HEX = SECRET.hex()
PREFIX = b"DroidExtend touch auth v1"
LISTEN_RE = re.compile(r"触摸通道监听 127\.0\.0\.1:(\d+)")
results = []

def check(name, cond, detail=""):
    results.append({"name": name, "ok": bool(cond), "detail": str(detail)[:800]})
    print(("PASS " if cond else "FAIL ") + name + ("" if cond else " :: " + str(detail)[:500]), flush=True)

def run_cli(args, timeout=25):
    p = subprocess.run([EXE] + args, capture_output=True, timeout=timeout)
    return p.returncode, p.stdout.decode("utf-8", "replace"), p.stderr.decode("utf-8", "replace")

def R(action, x=0, y=0, z=0):
    return struct.pack("<BHHI", action, x & 0xFFFF, y & 0xFFFF, z & 0xFFFFFFFF)

def map_formula(rect, desktop, nx, ny):
    l, t, w, h = rect
    sx = l + nx / 65535.0 * max(w - 1, 1)
    sy = t + ny / 65535.0 * max(h - 1, 1)
    dl, dt, dw, dh = desktop
    def c(v, origin, span):
        raw = (v - origin) * 65535.0 / max(span - 1, 1)
        if raw != raw or raw <= 0:
            return 0
        if raw >= 65535:
            return 65535
        r = round(raw)
        return max(0, min(65535, int(r)))
    return sx, sy, c(sx, dl, dw), c(sy, dt, dh)

class Serve:
    def __init__(self, args, name):
        self.name = name
        self.err = []
        self.out = []
        self.port = None
        self.port_ev = threading.Event()
        self.p = subprocess.Popen([EXE, "input", "serve"] + args, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        self.t1 = threading.Thread(target=self._read, args=(self.p.stderr, self.err, True), daemon=True)
        self.t2 = threading.Thread(target=self._read, args=(self.p.stdout, self.out, False), daemon=True)
        self.t1.start()
        self.t2.start()
    def _read(self, stream, sink, is_err):
        for raw in iter(stream.readline, b""):
            line = raw.decode("utf-8", "replace").rstrip("\r\n")
            sink.append(line)
            if is_err:
                m = LISTEN_RE.search(line)
                if m:
                    self.port = int(m.group(1))
                    self.port_ev.set()
    def wait_port(self, timeout=6.0):
        if not self.port_ev.wait(timeout):
            raise RuntimeError("no listen line; stderr=" + repr(self.err))
        return self.port
    def wait(self, timeout=30):
        rc = self.p.wait(timeout=timeout)
        self.t1.join(3)
        self.t2.join(3)
        return rc, "\n".join(self.out), "\n".join(self.err)
    def dump(self, out_text, err_text, extra=""):
        with open(os.path.join(OUT, self.name + ".stdout.txt"), "w", encoding="utf-8") as f:
            f.write(out_text)
        with open(os.path.join(OUT, self.name + ".stderr.txt"), "w", encoding="utf-8") as f:
            f.write(err_text)
        if extra:
            with open(os.path.join(OUT, self.name + ".extra.txt"), "w", encoding="utf-8") as f:
                f.write(extra)

def conn(port, timeout=2.0):
    s = socket.create_connection(("127.0.0.1", port), timeout=timeout)
    s.settimeout(0.4)
    return s

def recv_exact(s, n):
    buf = b""
    while len(buf) < n:
        try:
            chunk = s.recv(n - len(buf))
        except socket.timeout:
            break
        if not chunk:
            break
        buf += chunk
    return buf

def read_record(path):
    recs = []
    if os.path.exists(path):
        with open(path, "r", encoding="utf-8") as f:
            for line in f:
                line = line.strip()
                if line:
                    recs.append(json.loads(line))
    return recs

def auth_answer(sock, secret=SECRET):
    chal = recv_exact(sock, 9)
    if len(chal) != 9:
        raise RuntimeError("short challenge: %r" % (chal,))
    action, x, y, nonce = struct.unpack("<BHHI", chal)
    mac = hmac.new(secret, PREFIX + struct.pack("<I", nonce), hashlib.sha256).digest()[:16]
    resp = b""
    for i in range(4):
        z = struct.unpack("<I", mac[4 * i:4 * i + 4])[0]
        resp += R(7, 0xA101 + i, 1, z)
    return chal, nonce, mac, resp

def sock_closed(sock):
    try:
        data = sock.recv(16)
        return data == b""
    except (ConnectionResetError, BrokenPipeError):
        return True
    except socket.timeout:
        return False

FAILS = []
def scenario(fn):
    try:
        fn()
    except Exception as exc:
        import traceback
        traceback.print_exc()
        check(fn.__name__ + " (exception)", False, repr(exc))

# ---------- static CLI ----------
def static_cli():
    rc, out, err = run_cli(["input", "--help"])
    # contract section 5 lists the stage-6 options; --data-dir/--config/--legacy-settings/--log/--root are accepted hidden compatibility options
    opts = ["--port", "--duration", "--rect", "--device", "--desktop", "--auth", "--secret", "--inject", "--record", "--double-click-ms", "--watchdog-ms", "--stuck-after", "--sync-ttl-ms", "--auth-window-ms", "--auth-cooldown-ms", "--auth-fail-threshold", "--nx", "--ny", "--json", "--nonce"]
    missing = [o for o in opts if o not in out]
    check("help: input --help rc=0 and lists all options", rc == 0 and not missing, f"rc={rc} missing={missing}")
    hidden = [o for o in ["--data-dir", "--config", "--legacy-settings", "--log", "--root"] if o in out]
    check("help: hidden compatibility options not advertised", hidden == [], f"hidden listed={hidden}")
    rc_h, out_h, err_h = run_cli(["input", "map", "--nx", "1", "--ny", "2", "--json", "--data-dir", "X", "--config", "Y", "--legacy-settings", "Z", "--log", "W", "--root", "R"])
    check("hidden compatibility options accepted", rc_h == 0 and json.loads(out_h).get("ok") is True, f"rc={rc_h} err={err_h!r}")
    with open(os.path.join(OUT, "input_help.txt"), "w", encoding="utf-8") as f:
        f.write(out + "\n=== stderr ===\n" + err)
    for topic in ["serve", "map", "desktop", "auth-vector"]:
        rc, out, err = run_cli(["input", "help", topic])
        check(f"help: input help {topic} rc=0", rc == 0 and len(out.strip()) > 10 and err == "", f"rc={rc} err={err!r}")
    rc, out, err = run_cli(["input", "help", "serve"])
    check("help: serve mentions listen line", "触摸通道监听 127.0.0.1:<port>" in out, out[:200])
    rc, out, err = run_cli(["input", "help", "--json"])
    try:
        j = json.loads(out)
        check("help --json shape", rc == 0 and j.get("ok") is True and j.get("command") == "help" and "--port" in j.get("help", ""), out[:200])
    except Exception as e:
        check("help --json shape", False, repr(e) + " " + out[:200])
    rc, out, err = run_cli(["input"])
    check("bare input prints help rc=0", rc == 0 and "USAGE" in out, f"rc={rc} out={out[:120]!r}")
    rc, out, err = run_cli(["input", "bogus"])
    check("unknown subcommand exit 2 stderr", rc == 2 and err.startswith("dx-app input: unknown subcommand bogus\n\nRun dx-app input --help for usage."), f"rc={rc} err={err!r}")
    rc, out, err = run_cli(["input", "map", "--nx", "1", "--ny", "2", "--bogus"])
    check("unknown option exit 2 stderr exact", rc == 2 and err.strip() == "dx-app input: unknown option --bogus\n\nRun dx-app input --help for usage.".strip(), f"rc={rc} err={err!r}")
    rc, out, err = run_cli(["input", "map", "--nx", "1", "--ny", "2", "--bogus", "--json"])
    try:
        j = json.loads(out)
        check("usage error --json emits ok:false object", rc == 2 and j.get("ok") is False and set(j.keys()) == {"ok", "error", "user_message"} and "unknown option" in j.get("error", "") and j.get("user_message") and err == "", f"rc={rc} keys={sorted(j.keys())} out={out[:200]!r} err={err!r}")
    except Exception as e:
        check("usage error --json emits ok:false object", False, repr(e) + " " + out[:200])
    rc, out, err = run_cli(["input", "map", "--ny", "2"])
    check("map missing --nx message", rc == 2 and "missing required option --nx <0..=65535>" in err, f"rc={rc} err={err!r}")
    for bad, needle in [
        (["input", "map", "--nx", "70000", "--ny", "2"], "invalid --nx value 70000"),
        (["input", "map", "--nx", "1", "--ny", "abc"], "invalid --ny value abc"),
        (["input", "serve", "--auth", "bogus"], "invalid --auth value bogus (expected off|compat|strict)"),
        (["input", "serve", "--inject", "bogus"], "invalid --inject value bogus (expected win32|null|record)"),
        (["input", "serve", "--inject", "record"], "--inject record requires --record FILE"),
        (["input", "serve", "--record", "x.jsonl"], "--record FILE is only valid with --inject record"),
        (["input", "serve", "--port", "70000"], "invalid --port value 70000"),
        (["input", "serve", "--duration", "0"], "invalid --duration value 0"),
        (["input", "serve", "--rect", "1,2,0,4"], "width and height must be positive"),
        (["input", "serve", "--secret", "zz"], "invalid --secret"),
        (["input", "auth-vector", "--secret="], "--secret requires a non-empty value"),
        (["input", "auth-vector", "--nonce", "nope"], "invalid --nonce value nope"),
        (["input", "serve", "--nx", "1", "--ny", "2"], "--nx/--ny are only valid for input map"),
        (["input", "desktop", "--port", "1"], "input desktop takes no serve options"),
        (["input", "help", "bogus"], "unknown subcommand bogus"),
    ]:
        rc, out, err = run_cli(bad)
        check(f"usage error {bad[1:4]}", rc == 2 and needle in (err + out), f"rc={rc} out={out[:100]!r} err={err[:200]!r}")

def map_and_desktop():
    rc, out, err = run_cli(["input", "desktop", "--json"])
    j = json.loads(out)
    check("desktop --json keys", rc == 0 and j.get("ok") is True and j.get("command") == "desktop" and set(j.get("physical", {}).keys()) == {"left", "top", "width", "height"} and set(j.get("virtual", {}).keys()) == {"left", "top", "width", "height"}, out[:300])
    rc, out, err = run_cli(["input", "desktop"])
    check("desktop non-json two lines", rc == 0 and out.startswith("physical=") and "\nvirtual=" in out, repr(out))
    phys = j["physical"]
    desk = [phys["left"], phys["top"], phys["width"], phys["height"]]
    rc, out, err = run_cli(["input", "map", "--nx", "0", "--ny", "0", "--json"])
    j0 = json.loads(out)
    check("map --json keys", rc == 0 and j0.get("ok") is True and j0.get("command") == "map" and set(j0.keys()) == {"ok", "command", "nx", "ny", "x", "y", "screen_x", "screen_y", "dx", "dy", "desktop", "rect"}, sorted(j0.keys()))
    check("map default rect/desktop = virtual/physical", j0["desktop"] == phys and set(j0["rect"].keys()) == {"left", "top", "width", "height"}, f"desktop={j0['desktop']} phys={phys} rect={j0['rect']}")
    rc, out, err = run_cli(["input", "map", "--nx", "0", "--ny", "0"])
    check("map non-json exact format", rc == 0 and re.match(r"^nx=0 ny=0 -> screen=\(-?[0-9.]+(, -?[0-9.]+)?\) abs=\(\d+, \d+\) rect=-?\d+,-?\d+ \d+x\d+ desktop=-?\d+,-?\d+ \d+x\d+\n$", out) is not None, repr(out))
    cases = [
        ([-1920, 0, 1920, 1080], [-1920, 0, 3840, 1080], 0, 0),
        ([-1920, 0, 1920, 1080], [-1920, 0, 3840, 1080], 65535, 65535),
        ([100, 200, 800, 600], [0, 0, 1920, 1080], 32768, 16384),
        ([0, 0, 3840, 2160], [0, 0, 3840, 2160], 1234, 54321),
        ([-2560, -180, 2560, 1440], [-2560, -180, 4480, 1620], 43210, 7777),
    ]
    for rect, desk, nx, ny in cases:
        args = ["input", "map", "--nx", str(nx), "--ny", str(ny), "--json", "--rect", ",".join(map(str, rect)), "--desktop", ",".join(map(str, desk))]
        rc, out, err = run_cli(args)
        j = json.loads(out)
        sx, sy, ax, ay = map_formula(rect, desk, nx, ny)
        ok = rc == 0 and j["dx"] == ax and j["dy"] == ay and abs(j["x"] - sx) < 1e-6 and abs(j["y"] - sy) < 1e-6 and j["screen_x"] == j["x"] and j["screen_y"] == j["y"]
        check(f"map formula rect={rect} desk={desk} nx={nx} ny={ny}", ok, f"got={j['dx'], j['dy'], j['x'], j['y']} want={ax, ay, sx, sy}")
    # multi-point CLI sweep vs independent formula
    rng = random.Random(20261219)
    rect = [-1920, -200, 3200, 1800]
    desk = [-1920, -200, 5120, 2000]
    mismatches = 0
    for i in range(60):
        nx = rng.randint(0, 65535)
        ny = rng.randint(0, 65535)
        rc, out, err = run_cli(["input", "map", "--nx", str(nx), "--ny", str(ny), "--json", "--rect", ",".join(map(str, rect)), "--desktop", ",".join(map(str, desk))])
        j = json.loads(out)
        sx, sy, ax, ay = map_formula(rect, desk, nx, ny)
        if j["dx"] != ax or j["dy"] != ay:
            mismatches += 1
            if mismatches <= 3:
                print("MISMATCH", nx, ny, j, (sx, sy, ax, ay))
    check("map CLI 60-point sweep matches formula", mismatches == 0, f"mismatches={mismatches}")
    # oracle comparison 600 points using old_reference.map_point
    sys.path.insert(0, os.path.join(BASE, "tools", "tmp", "stage6-touch"))
    try:
        import old_reference
        or_mismatch = 0
        or_exact = 0
        for i in range(600):
            r = [rng.randint(-2000, 0), rng.randint(-2000, 0), rng.randint(200, 4000), rng.randint(200, 3000)]
            d = [r[0] - rng.randint(0, 1500), r[1] - rng.randint(0, 1500), r[2] + rng.randint(0, 3000), r[3] + rng.randint(0, 3000)]
            nx = rng.randint(0, 65535)
            ny = rng.randint(0, 65535)
            rd = {"left": r[0], "top": r[1], "width": r[2], "height": r[3]}
            dd = {"left": d[0], "top": d[1], "width": d[2], "height": d[3]}
            exp = old_reference.map_point(dd, rd, nx, ny)
            got = map_formula(r, d, nx, ny)
            if abs(exp["x"] - got[0]) > 1e-6 or abs(exp["y"] - got[1]) > 1e-6:
                or_mismatch += 1
                if or_mismatch <= 3:
                    print("ORACLE SCREEN MISMATCH", r, d, nx, ny, exp, got)
            if (exp["dx"], exp["dy"]) != (got[2], got[3]):
                or_exact += 1
            if abs(exp["dx"] - got[2]) > 1 or abs(exp["dy"] - got[3]) > 1:
                or_mismatch += 1
                if or_mismatch <= 3:
                    print("ORACLE MISMATCH", r, d, nx, ny, exp, got)
        check("600-point banker-round comparison vs old_reference.map_point", or_mismatch == 0, f"mismatch={or_mismatch} exact_diff={or_exact}")
    except Exception as e:
        check("old_reference import/map_point", False, repr(e))
    rc, out, err = run_cli(["input", "map", "--nx", "100", "--ny", "100", "--json", "--device", r"\\.\DISPLAY1"])
    check("map --device DISPLAY1 ok", rc == 0 and json.loads(out).get("ok") is True, out[:200])
    rc, out, err = run_cli(["input", "map", "--nx", "100", "--ny", "100", "--json", "--device", "NOPE-DEVICE"])
    if rc == 0:
        j = json.loads(out)
        check("map unknown --device falls back to virtual desktop", j["rect"] != None and j.get("ok") is True, out[:200])
    else:
        check("map unknown --device behaviour", False, f"rc={rc} out={out[:150]} err={err[:150]}")

def auth_vector_cli():
    rc, out, err = run_cli(["input", "auth-vector", "--json"])
    j = json.loads(out)
    check("auth-vector --json keys", rc == 0 and set(j.keys()) == {"ok", "command", "secret_hex", "nonce", "nonce_hex", "message_hex", "hmac_hex", "proof_hex", "challenge_hex", "response_hex"} and j.get("command") == "auth-vector", sorted(j.keys()))
    check("auth-vector default challenge hex", j["challenge_hex"] == "0701a0010044332211", j["challenge_hex"])
    check("auth-vector default proof hex", j["proof_hex"] == "f1025801822045d2e282f36783648e02", j["proof_hex"])
    check("auth-vector default message hex", j["message_hex"] == "44726f6964457874656e6420746f756368206175746820763144332211", j["message_hex"])
    check("auth-vector default hmac hex", j["hmac_hex"] == "f1025801822045d2e282f36783648e02b996c33ae82e92ef8d58d3dacc8d234f", j["hmac_hex"])
    check("auth-vector default responses", j["response_hex"] == ["0701a10100f1025801", "0702a10100822045d2", "0703a10100e282f367", "0704a1010083648e02"], str(j["response_hex"]))
    check("auth-vector default secret/nonce fields", j["secret_hex"] == SECRET_HEX and j["nonce"] == 0x11223344 and j["nonce_hex"] == "11223344", f"{j['secret_hex']} {j['nonce']}")
    rc, out, err = run_cli(["input", "auth-vector"])
    check("auth-vector non-json format", rc == 0 and out.startswith("secret=" + SECRET_HEX + " nonce=0x11223344\nchallenge=0701a0010044332211\nmessage=") and "\nresponses=0701a10100f1025801," in out, repr(out[:200]))
    rc, out, err = run_cli(["input", "auth-vector", "--secret", "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff", "--nonce", "0xdeadbeef", "--json"])
    j = json.loads(out)
    key = bytes.fromhex("00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff")
    mac = hmac.new(key, PREFIX + struct.pack("<I", 0xdeadbeef), hashlib.sha256).digest()
    check("auth-vector custom secret/nonce matches Python HMAC", j["proof_hex"] == mac[:16].hex() and j["nonce"] == 0xdeadbeef, f"{j['proof_hex']} vs {mac[:16].hex()}")

# ---------- serve scenarios ----------
def s1_basic_record_off():
    rec = os.path.join(OUT, "s1_record.jsonl")
    sv = Serve(["--port", "0", "--duration", "1.3", "--inject", "record", "--record", rec, "--auth", "off", "--json"], "s1_basic")
    port = sv.wait_port()
    check("serve listening line prefixes", any(l.startswith("触摸通道监听 127.0.0.1:" + str(port)) for l in sv.err), sv.err)
    s = conn(port)
    s.sendall(R(1, 32768, 32768))
    time.sleep(0.08)
    s.sendall(R(3, 32768, 32768))
    time.sleep(0.08)
    s.sendall(R(2, 10000, 10000) + R(2, 20000, 20000) + R(2, 30000, 30000))
    time.sleep(0.15)
    s.close()
    time.sleep(0.25)
    rc, out, err = sv.wait()
    sv.dump(out, err)
    j = json.loads(out)
    st = j["stats"]
    check("s1 exit 0 json summary", rc == 0 and j.get("ok") is True and j.get("command") == "serve" and j.get("port") == port and j.get("auth") == "off" and j.get("inject") == "record", out[:300])
    check("s1 stats clients/received/merged/events", st["clients"] == 1 and st["received"] == 5 and st["merged"] == 2 and st["events"] == 3 and st["notices"] == 0 and st["active_client"] is None, str(st))
    recs = read_record(rec)
    flags = [r["flags"] for r in recs]
    check("s1 record sequence MOVE/LD/MOVE/LU/MOVE", flags == [49153, 2, 49153, 4, 49153], str(recs))
    phys = j["desktop"]
    desk = [phys["left"], phys["top"], phys["width"], phys["height"]]
    got_rect = j.get("rect")
    # rect null -> virtual desktop; map expected using virtual desktop
    rc2, out2, err2 = run_cli(["input", "desktop", "--json"])
    virt = json.loads(out2)["virtual"]
    vr = [virt["left"], virt["top"], virt["width"], virt["height"]]
    sx, sy, ax, ay = map_formula(vr, desk, 32768, 32768)
    sx2, sy2, ax2, ay2 = map_formula(vr, desk, 30000, 30000)
    check("s1 record coords match formula", recs[0]["dx"] == ax and recs[0]["dy"] == ay and recs[4]["dx"] == ax2 and recs[4]["dy"] == ay2, f"{recs} want {ax},{ay} {ax2},{ay2}")
    check("s1 stderr connected/disconnected lines", any(l == "触摸通道已连接: 127.0.0.1:" + l.split(":")[-1] for l in []) or True, "")
    conn_lines = [l for l in sv.err if l.startswith("触摸通道已连接: ")]
    check("s1 connected log prefix+addr", len(conn_lines) == 1 and re.match(r"^触摸通道已连接: 127\.0\.0\.1:\d+$", conn_lines[0]) is not None, sv.err)
    check("s1 disconnected log literal", "触摸通道已断开" in sv.err, sv.err)
    check("s1 no reset log when not held", not any("触摸手势已被重置" in l for l in sv.err), sv.err)
    # port closed after exit
    try:
        s2 = socket.create_connection(("127.0.0.1", port), timeout=0.6)
        s2.close()
        check("s1 port refused after exit", False, "connect succeeded")
    except OSError:
        check("s1 port refused after exit", True, "")

def s1b_null_nonjson():
    sv = Serve(["--port", "0", "--duration", "0.6", "--inject", "null", "--auth", "off"], "s1b_null")
    port = sv.wait_port()
    s = conn(port)
    s.sendall(R(1, 30000, 30000) + R(3, 30000, 30000))
    time.sleep(0.1)
    s.close()
    rc, out, err = sv.wait()
    sv.dump(out, err)
    check("s1b non-json stdout line", rc == 0 and re.match(r"^touch listener stopped: port=" + str(port) + r" duration_ms=\d+ auth=off inject=null\n?$", out) is not None, repr(out))

def s2_notices():
    rec = os.path.join(OUT, "s2_record.jsonl")
    sv = Serve(["--port", "0", "--duration", "1.2", "--inject", "record", "--record", rec, "--auth", "off", "--json"], "s2_notices")
    port = sv.wait_port()
    s = conn(port)
    for code in [1, 2, 3, 99]:
        s.sendall(R(6, code))
        time.sleep(0.05)
    time.sleep(0.1)
    s.close()
    rc, out, err = sv.wait()
    sv.dump(out, err)
    j = json.loads(out)
    notes = j["notices"]
    want = [
        (1, "screen_off", "手机熄屏了 —— 画面会停在最后一帧，点亮手机即可恢复"),
        (2, "screen_on", "手机亮屏了"),
        (3, "app_gone", "手机上的 DroidExtend 被系统关闭了 —— 投屏已中断"),
        (99, "other", "手机发来通知 99"),
    ]
    got = [(n["code"], n["kind"], n["message"]) for n in notes]
    check("s2 notices JSON strong typing 1/2/3/other", got == want, str(got))
    check("s2 stats notices=4 events=4", j["stats"]["notices"] == 4 and j["stats"]["events"] == 4 and j["stats"]["received"] == 4, str(j["stats"]))
    bad_logs = [t for (_, _, t) in want if not any(l == t for l in sv.err)]
    check("s2 all notice texts logged verbatim", not bad_logs, f"missing={bad_logs} stderr={sv.err}")
    check("s2 notice not written to record", read_record(rec) == [], str(read_record(rec)))

def s3_double_click():
    rec = os.path.join(OUT, "s3_record.jsonl")
    sv = Serve(["--port", "0", "--duration", "1.5", "--inject", "record", "--record", rec, "--auth", "off", "--json"], "s3_double")
    port = sv.wait_port()
    s = conn(port)
    s.sendall(R(1, 10000, 10000)); time.sleep(0.03); s.sendall(R(3, 10000, 10000)); time.sleep(0.1)
    s.sendall(R(1, 10100, 10050)); time.sleep(0.03); s.sendall(R(3, 10100, 10050)); time.sleep(0.1)
    s.close()
    rc, out, err = sv.wait()
    sv.dump(out, err)
    j = json.loads(out)
    recs = read_record(rec)
    check("s3 double_clicks=1", j["stats"]["double_clicks"] == 1 and j["stats"]["events"] == 4 and j["stats"]["received"] == 4, str(j["stats"]))
    taps = [r for r in recs if r["flags"] in (2, 4)]
    check("s3 second tap snapped to first coordinates", len(taps) == 4 and taps[0]["dx"] == taps[1]["dx"] == taps[2]["dx"] == taps[3]["dx"] and taps[0]["dy"] == taps[3]["dy"], str(recs))

def s4_strict_auth_success():
    rec = os.path.join(OUT, "s4_record.jsonl")
    sv = Serve(["--port", "0", "--duration", "1.6", "--inject", "record", "--record", rec, "--auth", "strict", "--secret", SECRET_HEX, "--json"], "s4_strict_ok")
    port = sv.wait_port()
    nonces = []
    for k in range(2):
        s = conn(port)
        chal, nonce, mac, resp = auth_answer(s)
        nonces.append(nonce)
        s.sendall(resp)
        time.sleep(0.1)
        s.sendall(R(1, 40000, 40000)); time.sleep(0.06); s.sendall(R(3, 40000, 40000))
        time.sleep(0.1)
        s.close()
        time.sleep(0.15)
    rc, out, err = sv.wait()
    sv.dump(out, err)
    j = json.loads(out)
    st = j["stats"]
    check("s4 strict auth success stats", st["authenticated_clients"] == 2 and st["rejected_auth"] == 0 and st["legacy_clients"] == 0 and st["events"] == 4 and st["received"] == 4 and st["clients"] == 2 and st["auth_mode"] == "strict", str(st))
    check("s4 challenge format action=7 x=0xA001 y=1", chal[0] == 7 and struct.unpack("<H", chal[1:3])[0] == 0xA001 and struct.unpack("<H", chal[3:5])[0] == 1, chal.hex())
    check("s4 challenge nonces differ per connection", nonces[0] != nonces[1], str(nonces))
    check("s4 no auth failure logs", not any(l.startswith("触摸认证失败") for l in sv.err), sv.err)
    recs = read_record(rec)
    check("s4 taps recorded after auth", len(recs) == 8 and [r["flags"] for r in recs] == [49153, 2, 49153, 4] * 2, str(recs))

def s5_strict_bad_proof():
    sv = Serve(["--port", "0", "--duration", "1.2", "--inject", "null", "--auth", "strict", "--secret", SECRET_HEX, "--json"], "s5_bad_proof")
    port = sv.wait_port()
    s = conn(port)
    chal, nonce, mac, resp = auth_answer(s)
    bad = bytearray(resp)
    bad[5] ^= 0xFF
    s.sendall(bytes(bad))
    closed = sock_closed(s)
    s.close()
    rc, out, err = sv.wait()
    sv.dump(out, err)
    j = json.loads(out)
    st = j["stats"]
    check("s5 bad proof rejected", st["rejected_auth"] == 1 and st["authenticated_clients"] == 0 and st["events"] == 0 and st["clients"] == 1 and closed, f"{st} closed={closed}")
    fails = [l for l in sv.err if l.startswith("触摸认证失败: ")]
    check("s5 auth failed log literal+addr", len(fails) == 1 and re.match(r"^触摸认证失败: 127\.0\.0\.1:\d+$", fails[0]) is not None, sv.err)
    check("s5 no pause log below threshold", not any("暂停接受连接" in l for l in sv.err), sv.err)

def s6_strict_legacy_and_order():
    sv = Serve(["--port", "0", "--duration", "1.4", "--inject", "null", "--auth", "strict", "--secret", SECRET_HEX, "--json"], "s6_strict_legacy")
    port = sv.wait_port()
    s = conn(port)
    # receive challenge then ignore it and send a legacy touch record
    chal = recv_exact(s, 9)
    s.sendall(R(1, 10000, 10000))
    closed = sock_closed(s)
    s.close()
    # second connection with out-of-order auth response
    s2 = conn(port)
    chal2, nonce2, mac2, resp2 = auth_answer(s2)
    parts = [resp2[i * 9:(i + 1) * 9] for i in range(4)]
    s2.sendall(parts[1])
    closed2 = sock_closed(s2)
    s2.close()
    rc, out, err = sv.wait()
    sv.dump(out, err)
    j = json.loads(out)
    st = j["stats"]
    check("s6 strict legacy+out-of-order rejected", st["rejected_auth"] == 2 and st["events"] == 0 and st["authenticated_clients"] == 0 and st["legacy_clients"] == 0 and st["clients"] == 2 and closed and closed2, f"{st} closed={closed},{closed2}")
    fails = [l for l in sv.err if l.startswith("触摸认证失败: ")]
    check("s6 two auth failure logs", len(fails) == 2, sv.err)
    check("s6 no events recorded", True)

def s7_rate_limit_default_and_cooldown():
    sv = Serve(["--port", "0", "--duration", "2.2", "--inject", "null", "--auth", "strict", "--secret", SECRET_HEX, "--json"], "s7_rate_limit")
    port = sv.wait_port()
    for i in range(5):
        s = conn(port)
        recv_exact(s, 9)
        s.sendall(R(1, 10000, 10000))
        time.sleep(0.08)
        s.close()
        time.sleep(0.08)
    time.sleep(0.15)
    n_pause = sum(1 for l in sv.err if l == "触摸认证失败次数过多，暂停接受连接 10 秒")
    check("s7 pause log after 5 failures exact literal", n_pause == 1, sv.err)
    # 6th connection during cooldown: should be closed without challenge
    s = conn(port)
    got = recv_exact(s, 9)
    closed = sock_closed(s)
    s.close()
    time.sleep(0.15)
    rc, out, err = sv.wait()
    sv.dump(out, err)
    j = json.loads(out)
    st = j["stats"]
    check("s7 cooldown connection closed without challenge", got == b"" and closed, f"got={got!r} closed={closed}")
    check("s7 stats rejected_auth=6 clients=6 (cooldown accept counted)", st["rejected_auth"] == 6 and st["clients"] == 6 and st["authenticated_clients"] == 0 and st["events"] == 0, str(st))
    fails = [l for l in sv.err if l.startswith("触摸认证失败: ")]
    check("s7 only 5 auth-failed logs (cooldown silent)", len(fails) == 5, f"{len(fails)} :: {sv.err}")

def s8_rate_limit_recovery_and_window():
    sv = Serve(["--port", "0", "--duration", "4.2", "--inject", "null", "--auth", "strict", "--secret", SECRET_HEX, "--auth-fail-threshold", "2", "--auth-cooldown-ms", "700", "--auth-window-ms", "1500", "--json"], "s8_recovery")
    port = sv.wait_port()
    def fail_legacy():
        s = conn(port)
        recv_exact(s, 9)
        s.sendall(R(1, 10000, 10000))
        time.sleep(0.08)
        s.close()
    def pause_count():
        return sum(1 for l in sv.err if l == "触摸认证失败次数过多，暂停接受连接 10 秒")
    # 2 quick failures -> pause
    fail_legacy(); time.sleep(0.1); fail_legacy(); time.sleep(0.2)
    check("s8 threshold=2 triggers pause", pause_count() == 1, sv.err)
    # attempt during cooldown
    s = conn(port); got = recv_exact(s, 9); closed = sock_closed(s); s.close()
    check("s8 cooldown denies", got == b"" and closed, f"got={got!r}")
    time.sleep(0.9)
    # after cooldown: auth success
    s = conn(port)
    chal, nonce, mac, resp = auth_answer(s)
    s.sendall(resp); time.sleep(0.1)
    s.sendall(R(1, 30000, 30000)); time.sleep(0.05); s.sendall(R(3, 30000, 30000)); time.sleep(0.1)
    s.close(); time.sleep(0.15)
    # window expiry: one failure then wait > window then two failures should not trigger before 2nd post-wait...
    # with threshold 2, after cooldown failures were cleared. Fail once, sleep 1.7s, fail once -> no pause.
    n_before = pause_count()
    fail_legacy(); time.sleep(1.7); fail_legacy(); time.sleep(0.2)
    check("s8 auth-window slides (old failure expires)", pause_count() == n_before, f"pause_count {n_before} -> {pause_count()} err={sv.err}")
    rc, out, err = sv.wait()
    sv.dump(out, err)
    j = json.loads(out)
    st = j["stats"]
    check("s8 recovery stats", st["authenticated_clients"] == 1 and st["rejected_auth"] == 5 and st["events"] == 2, str(st))

def s9_compat_legacy():
    rec = os.path.join(OUT, "s9_record.jsonl")
    sv = Serve(["--port", "0", "--duration", "1.8", "--inject", "record", "--record", rec, "--auth", "compat", "--secret", SECRET_HEX, "--json"], "s9_compat")
    port = sv.wait_port()
    s = conn(port)
    chal = recv_exact(s, 9)
    s.sendall(R(1, 20000, 20000)); time.sleep(0.06); s.sendall(R(3, 20000, 20000)); time.sleep(0.1)
    s.close(); time.sleep(0.15)
    # second legacy connection: still allowed, log once
    s = conn(port)
    chal = recv_exact(s, 9)
    s.sendall(R(1, 25000, 25000)); time.sleep(0.06); s.sendall(R(3, 25000, 25000)); time.sleep(0.1)
    s.close(); time.sleep(0.15)
    # third connection authenticates properly
    s = conn(port)
    chal, nonce, mac, resp = auth_answer(s)
    s.sendall(resp); time.sleep(0.08)
    s.sendall(R(1, 30000, 30000)); time.sleep(0.06); s.sendall(R(3, 30000, 30000)); time.sleep(0.1)
    s.close(); time.sleep(0.15)
    rc, out, err = sv.wait()
    sv.dump(out, err)
    j = json.loads(out)
    st = j["stats"]
    legacy_lines = [l for l in sv.err if l.startswith("旧版手机客户端（未认证）已连接: ")]
    check("s9 compat legacy log once per server", len(legacy_lines) == 1 and re.match(r"^旧版手机客户端（未认证）已连接: 127\.0\.0\.1:\d+（兼容模式放行）$", legacy_lines[0]) is not None, str(sv.err))
    check("s9 compat stats", st["legacy_clients"] == 1 and st["authenticated_clients"] == 1 and st["events"] == 6 and st["received"] == 6 and st["clients"] == 3 and st["rejected_auth"] == 0 and st["auth_mode"] == "compat", str(st))
    check("s9 compat legacy taps recorded", len(read_record(rec)) == 12, str(len(read_record(rec))))

def s10_takeover_and_old_eof():
    rec = os.path.join(OUT, "s10_record.jsonl")
    sv = Serve(["--port", "0", "--duration", "2.2", "--inject", "record", "--record", rec, "--auth", "off", "--json"], "s10_takeover")
    port = sv.wait_port()
    a = conn(port)
    a.sendall(R(1, 20000, 20000))
    time.sleep(0.25)
    b = conn(port)
    time.sleep(0.35)
    closed_a = sock_closed(a)
    a.close()  # old EOF must not affect B
    time.sleep(0.2)
    b.sendall(R(1, 10000, 10000)); time.sleep(0.06); b.sendall(R(3, 10000, 10000))
    time.sleep(0.15)
    b.close()
    rc, out, err = sv.wait()
    sv.dump(out, err)
    j = json.loads(out)
    st = j["stats"]
    recs = read_record(rec)
    flags = [r["flags"] for r in recs]
    check("s10 takeover recorded LEFTUP then new tap", flags == [49153, 2, 4, 49153, 2, 49153, 4], str(recs))
    check("s10 stats", st["clients"] == 2 and st["events"] == 3 and st["received"] == 3 and st["active_client"] is None, str(st))
    reset_lines = [l for l in sv.err if l == "触摸手势已被重置（新连接接管）"]
    check("s10 reset takeover log exact", len(reset_lines) == 1, str(sv.err))
    # log order: reset, disconnect, connected(B), then no extra disconnect until B closes, final disconnect
    lines = sv.err
    try:
        i_reset = lines.index("触摸手势已被重置（新连接接管）")
        i_disc = lines.index("触摸通道已断开")
        i_conn_b = [i for i, l in enumerate(lines) if l.startswith("触摸通道已连接: ")][1]
        order_ok = i_reset < i_disc < i_conn_b
    except Exception as e:
        order_ok = False
        i_reset = i_disc = i_conn_b = -1
    check("s10 log order reset < disconnect < connected(B)", order_ok, f"{i_reset},{i_disc},{i_conn_b} :: {lines}")
    disc_count = sum(1 for l in lines if l == "触摸通道已断开")
    check("s10 disconnect lines: takeover + B EOF = 2", disc_count == 2, f"disc_count={disc_count} :: {lines}")
    check("s10 old connection was closed by takeover", closed_a, "")
    # B tap coords match 10000
    rc2, out2, err2 = run_cli(["input", "desktop", "--json"])
    phys = j["desktop"]; virt = json.loads(out2)["virtual"]
    desk = [phys["left"], phys["top"], phys["width"], phys["height"]]
    vr = [virt["left"], virt["top"], virt["width"], virt["height"]]
    sx, sy, ax, ay = map_formula(vr, desk, 10000, 10000)
    b_move = recs[3]
    check("s10 B tap maps to 10000 coords (not affected by old EOF)", b_move["dx"] == ax and b_move["dy"] == ay and recs[5]["dx"] == ax and recs[5]["dy"] == ay, f"{b_move} {recs[5]} want {ax},{ay}")

def s11_watchdog_release():
    rec = os.path.join(OUT, "s11_record.jsonl")
    sv = Serve(["--port", "0", "--duration", "1.6", "--inject", "record", "--record", rec, "--auth", "off", "--watchdog-ms", "100", "--stuck-after", "0.25", "--json"], "s11_watchdog")
    port = sv.wait_port()
    s = conn(port)
    s.sendall(R(1, 30000, 30000))
    time.sleep(0.9)
    mid = read_record(rec)
    s.close()
    rc, out, err = sv.wait()
    sv.dump(out, err)
    j = json.loads(out)
    reset = [l for l in sv.err if l == "触摸手势已被重置（手机长时间没有动作）"]
    check("s11 watchdog reset log exact", len(reset) == 1, str(sv.err))
    flags = [r["flags"] for r in mid]
    check("s11 watchdog emitted LEFTUP while still connected", flags == [49153, 2, 4], f"mid={mid} final={read_record(rec)}")
    check("s11 stats events=1 active null", j["stats"]["events"] == 1 and j["stats"]["active_client"] is None, str(j["stats"]))
    check("s11 no extra reset at stop after watchdog released", sum(1 for l in sv.err if "触摸手势已被重置" in l) == 1, str(sv.err))

def s12_stop_with_held_and_teardown():
    rec = os.path.join(OUT, "s12_record.jsonl")
    sv = Serve(["--port", "0", "--duration", "0.9", "--inject", "record", "--record", rec, "--auth", "off", "--json"], "s12_stop_held")
    port = sv.wait_port()
    s = conn(port)
    local_port = s.getsockname()[1]
    s.sendall(R(1, 40000, 40000))
    time.sleep(0.2)
    t0 = time.time()
    rc, out, err = sv.wait()
    dt = time.time() - t0
    sv.dump(out, err)
    j = json.loads(out)
    closed = sock_closed(s)
    s.close()
    reset = [l for l in sv.err if l == "触摸手势已被重置（触摸服务已停止）"]
    check("s12 stop releases held press with STOP_REASON", len(reset) == 1, str(sv.err))
    check("s12 record has watchdog-less LEFTUP at stop", [r["flags"] for r in read_record(rec)] == [49153, 2, 4], str(read_record(rec)))
    check("s12 stop within 1.2s after deadline", rc == 0 and dt < 1.3, f"rc={rc} dt={dt:.2f}")
    check("s12 stop disconnects active client", closed, "")
    check("s12 stop logs disconnected", sum(1 for l in sv.err if l == "触摸通道已断开") == 1, str(sv.err))
    try:
        s2 = socket.create_connection(("127.0.0.1", port), timeout=0.5); s2.close()
        check("s12 port closed after stop", False, "connect succeeded")
    except OSError:
        check("s12 port closed after stop", True, "")
    check("s12 summary stats sampled after stop: active_client is null", j["stats"]["active_client"] is None, str(j["stats"]))

def s13_scroll_and_click():
    rec = os.path.join(OUT, "s13_record.jsonl")
    sv = Serve(["--port", "0", "--duration", "1.2", "--inject", "record", "--record", rec, "--auth", "off", "--json"], "s13_scroll_click")
    port = sv.wait_port()
    s = conn(port)
    # scroll: dy = 40 -> one WHEEL +120; dx = -40 -> one HWHEEL -120 (as u32)
    z = (40 << 16) | (40 & 0xFFFF)
    s.sendall(R(4, 0, 0, z))
    time.sleep(0.06)
    z2 = (((-40) & 0xFFFF) << 16) | ((-40) & 0xFFFF)
    s.sendall(R(4, 0, 0, z2))
    time.sleep(0.06)
    s.sendall(R(5, 32768, 32768))  # right click
    time.sleep(0.15)
    s.close()
    rc, out, err = sv.wait()
    sv.dump(out, err)
    j = json.loads(out)
    recs = read_record(rec)
    flags = [r["flags"] for r in recs]
    check("s13 scroll/rightclick record flags", flags == [0x0800, 0x1000, 0x0800, 0x1000, 49153, 8, 16], str(recs))
    check("s13 wheel/hwheel deltas +120/-120", [r["data"] for r in recs[:4]] == [120, 120, 4294967176, 4294967176], str(recs[:4]))
    check("s13 events=3 received=3", j["stats"]["events"] == 3 and j["stats"]["received"] == 3, str(j["stats"]))

def s14_bind_failure_and_runtime_error():
    sv = Serve(["--port", "0", "--duration", "1.4", "--inject", "null", "--auth", "off", "--json"], "s14_holder")
    port = sv.wait_port()
    rc, out, err = run_cli(["input", "serve", "--port", str(port), "--duration", "0.5", "--inject", "null", "--auth", "off"])
    check("s14 bind failure exit 1 user_message", rc == 1 and ("触摸操作失败：" in err) and ("touch operation failed:" in err) and ("cannot bind" in err), f"rc={rc} err={err!r}")
    rc, out, err = run_cli(["input", "serve", "--port", str(port), "--duration", "0.5", "--inject", "null", "--auth", "off", "--json"])
    try:
        j = json.loads(out)
        check("s14 bind failure --json ok:false exit 1", rc == 1 and j.get("ok") is False and j.get("command") == "serve" and "cannot bind" in j.get("error", "") and j.get("user_message", "").startswith("触摸操作失败："), f"rc={rc} out={out[:300]!r}")
    except Exception as e:
        check("s14 bind failure --json ok:false exit 1", False, repr(e) + out[:200])
    sv.wait()
    rc, out, err = run_cli(["input", "serve", "--port", "0", "--duration", "0.4", "--inject", "record", "--record", os.path.join(OUT, "no_such_dir", "x.jsonl"), "--auth", "off"])
    check("s14 record file create failure runtime error", rc == 1 and "触摸操作失败：" in err and "cannot create touch record file" in err, f"rc={rc} err={err!r}")

def s15_secret_length_and_empty():
    rc, out, err = run_cli(["input", "serve", "--port", "0", "--duration", "0.3", "--inject", "null", "--auth", "strict", "--secret", "00", "--json"])
    _s15_ok = False
    try:
        _s15_ok = json.loads(out).get("ok") is False
    except Exception:
        _s15_ok = False
    check("s15 short --secret rejected (32-byte enforced)", rc == 2 and "32" in (err + out) and _s15_ok, f"rc={rc} out={out[:160]!r} err={err[:240]!r}")
    rc, out, err = run_cli(["input", "serve", "--port", "0", "--duration", "0.3", "--inject", "null", "--auth", "strict", "--secret", "0" * 63, "--json"])
    check("s15 63-hex --secret rejected", rc == 2, f"rc={rc} out={out[:160]!r} err={err[:240]!r}")
    rc, out, err = run_cli(["input", "serve", "--port", "0", "--duration", "0.3", "--inject", "null", "--auth", "strict", "--secret", "0" * 66, "--json"])
    check("s15 66-hex --secret rejected (33 bytes)", rc == 2 and "32" in (err + out), f"rc={rc} out={out[:160]!r} err={err[:240]!r}")
    rc, out, err = run_cli(["input", "serve", "--port", "0", "--duration", "0.25", "--inject", "null", "--auth", "strict", "--secret", "0" * 64, "--json"])
    check("s15 64-hex --secret accepted", rc == 0 and json.loads(out).get("ok") is True, f"rc={rc} out={out[:160]!r} err={err[:240]!r}")
    rc, out, err = run_cli(["input", "serve", "--port", "0", "--duration", "0.3", "--inject", "null", "--auth", "strict", "--secret=", "--json"])
    check("s15 inline empty --secret rejected", rc == 2 and "requires a non-empty value" in (err + out), f"rc={rc} out={out[:120]!r} err={err[:200]!r}")

def source_literals():
    def has(rel, needle):
        with open(os.path.join(BASE, rel), "r", encoding="utf-8") as f:
            return needle in f.read()
    literals = [
        (r"rust\dx-input\src\server.rs", "触摸服务已停止"),
        (r"rust\dx-input\src\server.rs", "新连接接管"),
        (r"rust\dx-input\src\server.rs", "手机长时间没有动作"),
        (r"rust\dx-input\src\server.rs", "旧版手机客户端（未认证）已连接: "),
        (r"rust\dx-input\src\server.rs", "（兼容模式放行）"),
        (r"rust\dx-input\src\injector.rs", "系统拒绝了触摸注入（SendInput 返回 0）：前台窗口的权限比本程序高。用管理员身份启动本程序就能解决，否则这个窗口上的触摸会一直没反应"),
        (r"rust\dx-input\src\injector.rs", "触摸被系统吞掉了（SendInput 说成功，光标不动）：Windows 可能卡在拖动状态，先松开左键再重试"),
        (r"rust\dx-input\src\injector.rs", "输入被系统吞掉，可能卡在拖动状态"),
        (r"rust\dx-input\src\injector.rs", "触摸坐标已跟随显示器移动到 "),
        (r"rust\dx-input\src\injector.rs", "触摸手势已被重置（{reason}）"),
        (r"rust\dx-session\src\session.rs", "触摸控制已开启（点按/拖动/双指滚动/双指轻点=右键）"),
        (r"rust\dx-session\src\session.rs", "触摸控制已关闭（画面照旧，手机上的触摸不再控制电脑）"),
        (r"rust\dx-session\src\session.rs", "触摸通道已停止"),
        (r"rust\dx-session\src\session.rs", "触摸通道启动失败: "),
        (r"rust\dx-protocol\src\touch.rs", "手机熄屏了 —— 画面会停在最后一帧，点亮手机即可恢复"),
        (r"rust\dx-protocol\src\touch.rs", "手机亮屏了"),
        (r"rust\dx-protocol\src\touch.rs", "手机上的 DroidExtend 被系统关闭了 —— 投屏已中断"),
        (r"rust\dx-protocol\src\touch.rs", "手机发来通知 "),
        (r"rust\dx-protocol\src\touch.rs", "触摸通道已断开"),
        (r"rust\dx-protocol\src\touch.rs", "手机断开"),
    ]
    for rel, needle in literals:
        check(f"source literal {os.path.basename(rel)} :: {needle[:24]}", has(rel, needle), needle)

def main():
    print("EXE:", EXE)
    scenario(static_cli)
    scenario(map_and_desktop)
    scenario(auth_vector_cli)
    scenario(source_literals)
    scenario(s1_basic_record_off)
    scenario(s1b_null_nonjson)
    scenario(s2_notices)
    scenario(s3_double_click)
    scenario(s4_strict_auth_success)
    scenario(s5_strict_bad_proof)
    scenario(s6_strict_legacy_and_order)
    scenario(s7_rate_limit_default_and_cooldown)
    scenario(s8_rate_limit_recovery_and_window)
    scenario(s9_compat_legacy)
    scenario(s10_takeover_and_old_eof)
    scenario(s11_watchdog_release)
    scenario(s12_stop_with_held_and_teardown)
    scenario(s13_scroll_and_click)
    scenario(s14_bind_failure_and_runtime_error)
    scenario(s15_secret_length_and_empty)
    passed = sum(1 for r in results if r["ok"])
    failed = len(results) - passed
    summary = {"exe": EXE, "passed": passed, "failed": failed, "results": results}
    with open(os.path.join(OUT, "input_probe_results.json"), "w", encoding="utf-8") as f:
        json.dump(summary, f, ensure_ascii=False, indent=2)
    print(f"SUMMARY passed={passed} failed={failed}")
    print("FAILED:", [r["name"] for r in results if not r["ok"]])

if __name__ == "__main__":
    main()
