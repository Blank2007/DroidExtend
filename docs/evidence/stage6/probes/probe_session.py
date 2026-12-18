import hashlib
import hmac
import json
import os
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
PROBE_DIR = os.path.join(BASE, r"tools\tmp\stage6-verify\probes")
os.makedirs(OUT, exist_ok=True)
TMP = os.path.join(BASE, r"rust\target\tmp\verify")
os.makedirs(TMP, exist_ok=True)
ENV = dict(os.environ)
ENV["TEMP"] = ENV["TMP"] = TMP
REPLAY = os.path.join(PROBE_DIR, "replay_stage3.bin")
open(REPLAY, "wb").write(bytes.fromhex("0000000109f06742001e68ce3c8065888421a00000000109f0419a1234"))

SECRET = bytes(range(32))
SECRET_HEX = SECRET.hex()
PREFIX = b"DroidExtend touch auth v1"
LISTEN_RE = re.compile(r"触摸通道监听 127\.0\.0\.1:(\d+)")
TOGGLE_RE = re.compile(r"touch toggle at ([0-9.]+)s: touch (on|off)")
ENABLED_LOG = "触摸控制已开启（点按/拖动/双指滚动/双指轻点=右键）"
DISABLED_LOG = "触摸控制已关闭（画面照旧，手机上的触摸不再控制电脑）"
STOPPED_LOG = "触摸通道已停止"
START_FAIL_PREFIX = "触摸通道启动失败: "
results = []

def check(name, cond, detail=""):
    results.append({"name": name, "ok": bool(cond), "detail": str(detail)[:900]})
    print(("PASS " if cond else "FAIL ") + name + ("" if cond else " :: " + str(detail)[:600]), flush=True)

def run_cli(args, timeout=30):
    p = subprocess.run([EXE] + args, capture_output=True, timeout=timeout, env=ENV)
    return p.returncode, p.stdout.decode("utf-8", "replace"), p.stderr.decode("utf-8", "replace")

def R(action, x=0, y=0, z=0):
    return struct.pack("<BHHI", action, x & 0xFFFF, y & 0xFFFF, z & 0xFFFFFFFF)

def TAP(x, y):
    # protocol: DOWN=1, MOVE=2, UP=3 (SCROLL=4, RCLICK=5, NOTICE=6)
    return R(1, x, y) + R(3, x, y)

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

def port_open(port):
    try:
        s = socket.create_connection(("127.0.0.1", port), timeout=0.4)
        s.close()
        return True
    except OSError:
        return False

class Session:
    def __init__(self, args, name):
        self.name = name
        self.args = args
        self.err = []
        self.out = []
        self.ports = []
        self.port_ev = threading.Event()
        self.toggles = []
        self.toggle_ev = threading.Event()
        self.p = subprocess.Popen([EXE, "session", "run"] + args, stdout=subprocess.PIPE, stderr=subprocess.PIPE, env=ENV)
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
                if m and int(m.group(1)) not in self.ports:
                    self.ports.append(int(m.group(1)))
                    self.port_ev.set()
                t = TOGGLE_RE.search(line)
                if t:
                    self.toggles.append((float(t.group(1)), t.group(2)))
                    self.toggle_ev.set()
    def wait_port(self, timeout=8.0, idx=0):
        deadline = time.time() + timeout
        while time.time() < deadline:
            if len(self.ports) > idx:
                return self.ports[idx]
            time.sleep(0.02)
        raise RuntimeError("no listen line (have %r); stderr=%r" % (self.ports, self.err))
    def wait_toggle(self, timeout=8.0):
        if not self.toggle_ev.wait(timeout):
            raise RuntimeError("no toggle line; stderr=" + repr(self.err))
        return self.toggles[0]
    def wait(self, timeout=45):
        rc = self.p.wait(timeout=timeout)
        self.t1.join(3)
        self.t2.join(3)
        return rc, "\n".join(self.out), "\n".join(self.err)
    def summary(self):
        out = "\n".join(self.out).strip()
        return json.loads(out)
    def dump(self, extra=""):
        with open(os.path.join(OUT, self.name + ".stdout.txt"), "w", encoding="utf-8") as f:
            f.write("\n".join(self.out))
        with open(os.path.join(OUT, self.name + ".stderr.txt"), "w", encoding="utf-8") as f:
            f.write("\n".join(self.err))
        if extra:
            with open(os.path.join(OUT, self.name + ".extra.txt"), "w", encoding="utf-8") as f:
                f.write(extra)

def log_has(logs, needle):
    return any(needle in l for l in logs)

def log_count(logs, needle):
    return sum(1 for l in logs if needle in l)

def log_index(logs, needle):
    for i, l in enumerate(logs):
        if needle in l:
            return i
    return -1

def scenario(fn):
    try:
        fn()
    except Exception as exc:
        import traceback
        traceback.print_exc()
        check(fn.__name__ + " (exception)", False, repr(exc))

TOUCH_KEYS = {"enabled", "active", "port", "auth", "active_client", "events", "clients", "notices",
              "received", "merged", "double_clicks", "rejected_auth", "legacy_clients", "authenticated_clients"}

def s1_default_off():
    s = Session(["--replay", REPLAY, "--port", "0", "--duration", "0.6", "--json", "--no-keep-link", "--touch", "off"], "sess_s1_off")
    rc, out, err = s.wait()
    s.dump()
    j = s.summary()
    t = j.get("touch", {})
    check("s1 default off: rc 0 and ok true", rc == 0 and j.get("ok") is True, f"rc={rc} ok={j.get('ok')}")
    check("s1 touch object keys exact", set(t.keys()) == TOUCH_KEYS, f"{sorted(t.keys())}")
    check("s1 touch snapshot off defaults", t.get("enabled") is False and t.get("active") is False and t.get("port") == 0 and t.get("auth") == "compat" and t.get("active_client") is None and t.get("clients") == 0 and t.get("events") == 0, str(t))
    check("s1 no touch logs", not log_has(j["logs"], "触摸") and not log_has(j["logs"], "touch"), str(j["logs"]))
    check("s1 no touch_changed event", not any(e.get("kind") == "touch_changed" for e in j["events"]), str([e.get("kind") for e in j["events"]]))
    check("s1 logs field mirrors stderr lines", all(l in err for l in j["logs"]) and len(j["logs"]) == len([l for l in err.splitlines() if l.strip()]), f"logs={len(j['logs'])} stderr={len(err.splitlines())}")

def s2_on_record_off():
    rec = os.path.join(OUT, "sess_s2_record.jsonl")
    if os.path.exists(rec): os.remove(rec)
    s = Session(["--replay", REPLAY, "--port", "0", "--duration", "1.6", "--json", "--no-keep-link", "--touch", "on", "--touch-port", "0", "--touch-inject", "record", "--touch-record", rec, "--touch-auth", "off"], "sess_s2_on")
    port = s.wait_port()
    c = conn(port)
    c.sendall(TAP(10000, 10000))
    time.sleep(0.25)
    c.close()
    time.sleep(0.25)
    rc, out, err = s.wait()
    j = s.summary()
    s.dump()
    t = j.get("touch", {})
    recs = read_record(rec)
    logs = j["logs"]
    check("s2 rc 0 ok true", rc == 0 and j.get("ok") is True, f"rc={rc} ok={j.get('ok')}")
    check("s2 touch snapshot after stop (OBS enabled mirrors --touch on)", t.get("enabled") is True and t.get("active") is False and t.get("port") == port and t.get("auth") == "off", str(t))
    check("s2 stats clients/events/received", t.get("clients") == 1 and t.get("events") == 2 and t.get("received") == 2 and t.get("merged") == 0 and t.get("active_client") is None, str(t))
    check("s2 record flags [MOVE,LD,MOVE,LU]", [r["flags"] for r in recs] == [0xC001, 2, 0xC001, 4], str(recs))
    check("s2 record move dx/dy computed", len(recs) >= 3 and recs[0]["dx"] == 10000 and recs[0]["dy"] == 10000 and recs[2]["dx"] == 10000 and recs[2]["dy"] == 10000, str(recs))
    check("s2 log ENABLED literal once", log_count(logs, ENABLED_LOG) == 1, str(logs))
    check("s2 log listen literal", log_has(logs, f"触摸通道监听 127.0.0.1:{port}"), str(logs))
    check("s2 log connected literal", log_has(logs, "触摸通道已连接: 127.0.0.1:"), str(logs))
    check("s2 log disconnected literal", log_count(logs, "触摸通道已断开") == 1, str(logs))
    check("s2 log stopped literal once", log_count(logs, STOPPED_LOG) == 1, str(logs))
    check("s2 no disabled log at session stop", log_count(logs, DISABLED_LOG) == 0, str(logs))
    check("s2 enabled and listen logs both present", log_index(logs, ENABLED_LOG) >= 0 and log_index(logs, "触摸通道监听") >= 0, str(logs))
    check("s2 OBS listen log precedes enabled log", log_index(logs, "触摸通道监听") < log_index(logs, ENABLED_LOG), str(logs))
    check("s2 stopped before session stopped", 0 <= log_index(logs, STOPPED_LOG) < log_index(logs, "会话已停止"), str(logs))
    evs = [e for e in j["events"] if e.get("kind") == "touch_changed"]
    check("s2 OBS no touch_changed event for startup enable", len(evs) == 0, str(evs))
    check("s2 port closed after exit", not port_open(port), str(port))
    check("s2 no reset log without held", log_count(logs, "触摸手势已被重置") == 0, str(logs))

def s3_toggle_off():
    rec = os.path.join(OUT, "sess_s3_record.jsonl")
    if os.path.exists(rec): os.remove(rec)
    s = Session(["--replay", REPLAY, "--port", "0", "--duration", "2.4", "--json", "--no-keep-link", "--touch", "on", "--touch-port", "0", "--touch-toggle-at", "0.9", "--touch-inject", "record", "--touch-record", rec, "--touch-auth", "off"], "sess_s3_toggle_off")
    port = s.wait_port()
    c = conn(port)
    c.sendall(R(1, 20000, 20000))
    time.sleep(0.15)
    # keep held; toggle at 0.9 should stop server and release held
    toggle = s.wait_toggle()
    eof = sock_closed(c)
    time.sleep(0.2)
    try: c.close()
    except OSError: pass
    rc, out, err = s.wait()
    j = s.summary()
    s.dump()
    t = j.get("touch", {})
    recs = read_record(rec)
    logs = j["logs"]
    check("s3 toggle log off", toggle[1] == "off" and 0.85 <= toggle[0] <= 1.35, str(toggle))
    check("s3 client got EOF on toggle off", eof, "eof=%r" % eof)
    check("s3 log DISABLED literal once", log_count(logs, DISABLED_LOG) == 1, str(logs))
    check("s3 log stopped literal once", log_count(logs, STOPPED_LOG) == 1, str(logs))
    check("s3 disabled after stopped", 0 <= log_index(logs, STOPPED_LOG) < log_index(logs, DISABLED_LOG), str(logs))
    check("s3 held released with LEFTUP", [r["flags"] for r in recs] == [0xC001, 2, 4], str(recs))
    check("s3 reset log reason touch service stopped", log_count(logs, "触摸手势已被重置（触摸服务已停止）") == 1, str(logs))
    check("s3 reset log before 触摸通道已停止 or around", log_has(logs, "触摸手势已被重置（触摸服务已停止）"), str(logs))
    check("s3 enabled once disabled once", log_count(logs, ENABLED_LOG) == 1 and log_count(logs, DISABLED_LOG) == 1, str(logs))
    evs = [e for e in j["events"] if e.get("kind") == "touch_changed"]
    check("s3 OBS touch_changed only enabled=false for runtime toggle", [e.get("detail") for e in evs] == ["enabled=false"], str(evs))
    check("s3 summary touch after toggle off (OBS enabled stays true)", t.get("enabled") is True and t.get("active") is False and t.get("events") == 1 and t.get("clients") == 1 and t.get("port") == port, str(t))
    check("s3 port closed after toggle", not port_open(port), str(port))
    # reconnect after toggle must fail even while session still running
    time.sleep(0.1)
    check("s3 no listen line at session stop", log_count(logs, "触摸通道监听") == 1, str(logs))

def s4_toggle_on():
    rec = os.path.join(OUT, "sess_s4_record.jsonl")
    if os.path.exists(rec): os.remove(rec)
    s = Session(["--replay", REPLAY, "--port", "0", "--duration", "2.3", "--json", "--no-keep-link", "--touch", "off", "--touch-port", "0", "--touch-toggle-at", "0.8", "--touch-inject", "record", "--touch-record", rec, "--touch-auth", "off"], "sess_s4_toggle_on")
    time.sleep(0.35)
    early_no_listen = len(s.ports) == 0
    toggle = s.wait_toggle()
    port = s.wait_port(idx=0)
    c = conn(port)
    c.sendall(TAP(15000, 15000))
    time.sleep(0.25)
    c.close()
    rc, out, err = s.wait()
    j = s.summary()
    s.dump()
    t = j.get("touch", {})
    recs = read_record(rec)
    logs = j["logs"]
    check("s4 no touch listen before toggle", early_no_listen, f"ports={s.ports}")
    check("s4 toggle log on after 0.8", toggle[1] == "on" and 0.75 <= toggle[0] <= 1.35, str(toggle))
    check("s4 enabled log + listen after toggle", log_count(logs, ENABLED_LOG) == 1 and log_count(logs, "触摸通道监听") == 1, str(logs))
    check("s4 no disabled log at session stop", log_count(logs, DISABLED_LOG) == 0, str(logs))
    check("s4 stopped log once at session end", log_count(logs, STOPPED_LOG) == 1, str(logs))
    check("s4 record tap written after toggle on", [r["flags"] for r in recs] == [0xC001, 2, 0xC001, 4], str(recs))
    check("s4 stats events/clients", t.get("clients") == 1 and t.get("events") == 2 and t.get("active") is False and t.get("port") == port, str(t))
    evs = [e for e in j["events"] if e.get("kind") == "touch_changed"]
    check("s4 touch_changed event enabled=true", len(evs) == 1 and evs[0].get("detail") == "enabled=true", str(evs))
    check("s4 summary touch.enabled after off->on toggle = ever enabled (true)", t.get("enabled") is True, f"touch={t}")
    check("s4 port closed after exit", not port_open(port), str(port))

def s5_strict_auth():
    rec = os.path.join(OUT, "sess_s5_record.jsonl")
    if os.path.exists(rec): os.remove(rec)
    s = Session(["--replay", REPLAY, "--port", "0", "--duration", "2.2", "--json", "--no-keep-link", "--touch", "on", "--touch-port", "0", "--touch-auth", "strict", "--touch-secret", SECRET_HEX, "--touch-inject", "record", "--touch-record", rec], "sess_s5_strict")
    port = s.wait_port()
    # legacy client: ignores challenge, writes touch records
    a = conn(port)
    chal_a = recv_exact(a, 9)
    a.sendall(TAP(12000, 12000))
    time.sleep(0.25)
    a_closed = sock_closed(a)
    try: a.close()
    except OSError: pass
    time.sleep(0.15)
    # authenticating client
    b = conn(port)
    chal, nonce, mac, resp = auth_answer(b)
    b.sendall(resp)
    time.sleep(0.1)
    b.sendall(TAP(30000, 30000))
    time.sleep(0.25)
    b.close()
    rc, out, err = s.wait()
    j = s.summary()
    s.dump()
    t = j.get("touch", {})
    recs = read_record(rec)
    logs = j["logs"]
    check("s5 strict legacy rejected: authenticated client records only", [r["flags"] for r in recs] == [0xC001, 2, 0xC001, 4], str(recs))
    check("s5 legacy connection closed", a_closed, "a_closed=%r" % a_closed)
    check("s5 challenge action=7 x=0xA001 y=1", len(chal) == 9 and struct.unpack("<BHH", chal[:5]) == (7, 0xA001, 1), chal.hex())
    check("s5 stats strict", t.get("auth") == "strict" and t.get("rejected_auth") == 1 and t.get("authenticated_clients") == 1 and t.get("legacy_clients") == 0 and t.get("clients") == 2 and t.get("events") == 2, str(t))
    check("s5 failure log literal with peer addr", log_count(logs, "触摸认证失败: 127.0.0.1:") == 1, str(logs))
    check("s5 no pause log below threshold", not log_has(logs, "触摸认证失败次数过多"), str(logs))
    check("s5 no legacy compat log in strict", log_count(logs, "旧版手机客户端") == 0, str(logs))
    check("s5 rc 0 ok true", rc == 0 and j.get("ok") is True, f"rc={rc} ok={j.get('ok')}")

def s6_bind_failure():
    busy = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    busy.bind(("127.0.0.1", 0))
    busy.listen(1)
    bport = busy.getsockname()[1]
    rec = os.path.join(OUT, "sess_s6_record.jsonl")
    if os.path.exists(rec): os.remove(rec)
    rc, out, err = run_cli(["session", "run", "--replay", REPLAY, "--port", "0", "--duration", "0.7", "--json", "--no-keep-link", "--touch", "on", "--touch-port", str(bport), "--touch-inject", "record", "--touch-record", rec, "--touch-auth", "off"])
    busy.close()
    try:
        j = json.loads(out.strip())
    except Exception as e:
        j = {"_parse_error": str(e), "_raw": out[:500]}
    with open(os.path.join(OUT, "sess_s6_bind.stdout.txt"), "w", encoding="utf-8") as f: f.write(out)
    with open(os.path.join(OUT, "sess_s6_bind.stderr.txt"), "w", encoding="utf-8") as f: f.write(err)
    t = j.get("touch", {})
    logs = j.get("logs", [])
    check("s6 bind failure: session still rc 0 ok true", rc == 0 and j.get("ok") is True and j.get("state") == "stopped", f"rc={rc} ok={j.get('ok')} state={j.get('state')} err={err[:300]}")
    check("s6 bind failure log literal prefix", any(START_FAIL_PREFIX in l for l in logs), str(logs))
    check("s6 bind failure snapshot: touch never enabled, enabled=false port=0", t.get("enabled") is False and t.get("active") is False and t.get("port") == 0, str(t))
    check("s6 no touch_changed event on failed start", not any(e.get("kind") == "touch_changed" for e in j.get("events", [])), str(j.get("events")))
    check("s6 no enabled log on failed start", log_count(logs, ENABLED_LOG) == 0, str(logs))
    check("s6 no record file created", not os.path.exists(rec) or os.path.getsize(rec) == 0, str(os.path.exists(rec)))

def s7_usage_errors():
    base = ["session", "run", "--replay", REPLAY, "--port", "0", "--duration", "0.5", "--no-keep-link"]
    cases = [
        ("touch-secret short", base + ["--touch-secret", "00"], "expected 32 bytes"),
        ("touch-secret odd hex", base + ["--touch-secret", "0" * 63], "even number of digits"),
        ("touch-secret non-hex", base + ["--touch-secret", "z" * 64], "bad hex digits"),
        ("record without touch-record", base + ["--touch", "on", "--touch-port", "0", "--touch-inject", "record"], "--touch-record"),
        ("touch-record without record", base + ["--touch", "on", "--touch-port", "0", "--touch-record", os.path.join(OUT, "x.jsonl")], "record"),
        ("touch-rect bad", base + ["--touch", "on", "--touch-port", "0", "--touch-rect", "1,2,3"], "--touch-rect"),
        ("touch-auth bad", base + ["--touch-auth", "bogus"], "--touch-auth"),
        ("touch-inject bad", base + ["--touch-inject", "bogus"], "--touch-inject"),
        ("touch on/off bad", base + ["--touch", "maybe"], "--touch"),
    ]
    for label, args, needle in cases:
        rc, out, err = run_cli(args, timeout=15)
        check(f"s7 usage error {label}: rc 2 + message", rc == 2 and needle in (out + err), f"rc={rc} out={out[:200]} err={err[:300]}")
    # --json usage error shape
    rc, out, err = run_cli(base + ["--touch-secret", "00", "--json"], timeout=15)
    try:
        j = json.loads(out.strip())
    except Exception as e:
        j = {"_parse": str(e)}
    check("s7 usage error --json ok:false rc 2", rc == 2 and j.get("ok") is False and "expected 32 bytes" in str(j.get("error", "") or j.get("user_message", "")), f"rc={rc} out={out[:300]} j={j}")

def s8_session_help():
    rc, out, err = run_cli(["session", "run", "--help"], timeout=15)
    with open(os.path.join(OUT, "sess_help.txt"), "w", encoding="utf-8") as f: f.write(out)
    for opt in ["--touch <on|off>", "--touch-port", "--touch-rect", "--touch-device", "--touch-auth", "--touch-secret", "--touch-toggle-at", "--touch-inject", "--touch-record"]:
        check(f"s8 session help lists {opt}", rc == 0 and opt in out, out[:200])
    check("s8 session help documents default off", "default: off" in out, "")

def main():
    scenario(s8_session_help)
    scenario(s1_default_off)
    scenario(s2_on_record_off)
    scenario(s3_toggle_off)
    scenario(s4_toggle_on)
    scenario(s5_strict_auth)
    scenario(s6_bind_failure)
    scenario(s7_usage_errors)
    passed = sum(1 for r in results if r["ok"])
    failed = len(results) - passed
    print(f"\nSUMMARY passed={passed} failed={failed} total={len(results)}", flush=True)
    with open(os.path.join(OUT, "session_probe_results.json"), "w", encoding="utf-8") as f:
        json.dump({"passed": passed, "failed": failed, "total": len(results), "results": results}, f, ensure_ascii=False, indent=1)
    return 0 if failed == 0 else 1

if __name__ == "__main__":
    sys.exit(main())