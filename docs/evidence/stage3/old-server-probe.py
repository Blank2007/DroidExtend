#!/usr/bin/env python3
"""Run the legacy Python host/server.py against fake_phone.py and dump the observed wire behavior."""
import json, os, socket, subprocess, sys, threading, time

REPO = r"D:/dsh projects/droid-extend"
sys.path.insert(0, os.path.join(REPO, "host"))
import server as oldserver  # noqa: E402

def free_port():
    s = socket.socket(); s.bind(("127.0.0.1", 0)); p = s.getsockname()[1]; s.close(); return p

def main():
    port = free_port()
    out = r"D:/probe_test/stage3_real/old-server-probe.json"
    logs = []
    units = [(b"OLD-FRAME-1-KEY" + b"K" * 50, True, 111000),
             (b"OLD-FRAME-2" + b"P" * 120, False, 222000),
             (b"OLD-FRAME-3" + b"P" * 300, False, 333000)]
    state = {}
    def on_client(addr):
        srv = state["srv"]
        time.sleep(0.05)
        note = "NVENC VBR Q20 \u00b7 40Mbps"
        srv.send_header(1920, 1080, 60, note)
        srv.put(units)
    srv = oldserver.StreamServer(port=port, log=lambda m: logs.append(str(m)), on_client=on_client)
    state["srv"] = srv
    srv.start()
    proc = subprocess.run([sys.executable, r"D:/probe_test/stage3_real/fake_phone.py",
                           "--port", str(port), "--duration", "1.2", "--hz", "120",
                           "--portrait", "1", "--stats-interval", "0.25",
                           "--keyframe-at", "0.3", "--log-at", "0.4", "--out", out],
                          capture_output=True, text=True, timeout=20)
    time.sleep(0.3)
    time.sleep(0.2)
    srv.stop()
    result = dict(port=port, phone_stdout=proc.stdout.strip(), phone_stderr=proc.stderr.strip(),
                  phone_returncode=proc.returncode, logs=logs,
                  server_stats=dict(srv.stats), client_hz=srv.client_hz,
                  keyframe_requests=srv.keyframe_requests,
                  client_portrait=srv.client_portrait, client_stats=srv.client_stats)
    with open(r"D:/probe_test/stage3_real/old-server-probe-raw.json", "w", encoding="utf-8") as f:
        json.dump(result, f, ensure_ascii=False, indent=2)
    print(json.dumps(result, ensure_ascii=False))

if __name__ == "__main__":
    main()
