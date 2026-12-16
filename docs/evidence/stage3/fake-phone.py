#!/usr/bin/env python3
"""Fake Android phone client for DroidExtend protocol tests.

Speaks DXS3/DXS2 receive + DXH1/DXP1/DXU1/DXL1/DXK1 uplink without needing a real phone.
Writes a JSON report to --out.
"""
import argparse, json, socket, struct, sys, time

MAX_UNIT = 8 * 1024 * 1024

def nal_types(payload):
    out = []
    i = 0
    n = len(payload)
    while i + 3 < n:
        if payload[i] == 0 and payload[i+1] == 0 and payload[i+2] == 1:
            out.append(payload[i+3] & 0x1f)
            i += 3
        elif i + 4 < n and payload[i] == 0 and payload[i+1] == 0 and payload[i+2] == 0 and payload[i+3] == 1:
            out.append(payload[i+4] & 0x1f)
            i += 4
        else:
            i += 1
    return out

def parse_header(buf):
    if len(buf) < 24:
        return None, 0, None
    magic = buf[0:4]
    if magic not in (b"DXS3", b"DXS2"):
        return None, 0, "bad magic %r" % (magic,)
    width, height, fps = struct.unpack("<III", buf[4:16])
    host_now_us = struct.unpack("<Q", buf[16:24])[0]
    if magic == b"DXS3":
        if len(buf) < 25:
            return None, 0, None
        note_len = buf[24]
        if len(buf) < 25 + note_len:
            return None, 0, None
        note = buf[25:25+note_len].decode("utf-8", "replace")
        consumed = 25 + note_len
    else:
        note = ""
        consumed = 24
    return dict(magic=magic.decode(), width=width, height=height, fps=fps,
                host_now_us=host_now_us, note=note, note_len=len(note.encode("utf-8"))), consumed, None

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--host", default="127.0.0.1")
    ap.add_argument("--port", type=int, required=True)
    ap.add_argument("--duration", type=float, default=8.0)
    ap.add_argument("--hz", type=int, default=120)
    ap.add_argument("--portrait", type=int, default=0)
    ap.add_argument("--late", type=float, default=0.0, help="wait this long before sending hello after connect")
    ap.add_argument("--no-hello", action="store_true")
    ap.add_argument("--no-stats", action="store_true")
    ap.add_argument("--stats-interval", type=float, default=0.5)
    ap.add_argument("--close-after", type=float, default=0.0)
    ap.add_argument("--no-read-after-header", type=float, default=0.0, help="stop reading frames after this many seconds (slow/stall test)")
    ap.add_argument("--start-read-at", type=float, default=0.0, help="do not read frames at all until this elapsed time")
    ap.add_argument("--keyframe-at", action="append", type=float, default=[])
    ap.add_argument("--log-at", action="append", type=float, default=[])
    ap.add_argument("--out", default="")
    args = ap.parse_args()

    t0 = time.time()
    sock = socket.create_connection((args.host, args.port), timeout=3.0)
    sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
    report = dict(connected=True, address=list(sock.getpeername()), hz=args.hz,
                  header=None, frames=0, keyframes=0, bytes=0, frames_bytes=[], first_frame_elapsed=None,
                  last_frame_elapsed=None, errors=[], uplink_sent=[], header_elapsed=None,
                  closed_by_peer=False, gone_after=None, strip_preview=None)

    def send(line):
        try:
            sock.sendall(line.encode("utf-8"))
            report["uplink_sent"].append(line.strip())
            return True
        except OSError:
            return False

    if not args.no_hello and args.late <= 0:
        if args.hz > 0:
            send("DXH1 %d\n" % args.hz)
        send("DXP1 %d\n" % args.portrait)
    hello_pending = args.late > 0 and not args.no_hello
    hello_sent_at = None

    sock.settimeout(0.2)
    hdr_parsed = False
    hdr_buf = b""
    frame_buf = b""
    body = b""
    keyframe_sent = set()
    log_sent = set()
    last_stats = time.time()
    last_byte_t = None
    stop_reading = False
    start_read_at = args.start_read_at
    close_at = args.close_after if args.close_after > 0 else None
    last_send_stats_t = 0.0
    recv_window = []
    hdr_consumed = 0
    header_hex = ""

    while True:
        now = time.time()
        elapsed = now - t0
        if elapsed >= args.duration or (close_at is not None and elapsed >= close_at):
            break
        if hello_pending and not hello_sent_at and elapsed >= args.late:
            if args.hz > 0:
                send("DXH1 %d\n" % args.hz)
            send("DXP1 %d\n" % args.portrait)
            hello_sent_at = elapsed
        if args.keyframe_at:
            for kt in args.keyframe_at:
                if elapsed >= kt and kt not in keyframe_sent:
                    send("DXK1\n")
                    keyframe_sent.add(kt)
        if args.log_at:
            for lt in args.log_at:
                if elapsed >= lt and lt not in log_sent:
                    send("DXL1 hello from fake phone\n")
                    log_sent.add(lt)

        if not args.no_stats and now - last_stats >= args.stats_interval:
            recent = [x for x in recv_window if now - x[0] <= 1.0]
            rfps = len(recent)
            kbps = int(sum(x[1] for x in recent) * 8 / 1024.0) if recent else 0
            latency = 12 if rfps else 0
            if send("DXU1 %d %d %d %d\n" % (rfps, rfps, kbps, latency)):
                last_stats = now
        last_send_stats_t = now

        should_read = True
        if start_read_at > 0 and elapsed < start_read_at:
            should_read = False
        if args.no_read_after_header > 0 and args.no_read_after_header < elapsed:
            stop_reading = True
        if stop_reading and hdr_parsed:
            should_read = False

        if should_read:
            try:
                chunk = sock.recv(65536)
            except socket.timeout:
                chunk = None
            except OSError as e:
                report["errors"].append("recv: %s" % e)
                break
            if chunk == b"":
                report["closed_by_peer"] = True
                break
            if chunk:
                now2 = time.time()
                if not hdr_parsed:
                    hdr_buf += chunk
                    parsed, consumed, err = parse_header(hdr_buf)
                    if err:
                        report["errors"].append(err)
                        break
                    if parsed is not None:
                        parsed["elapsed"] = round(now2 - t0, 4)
                        report["header"] = parsed
                        report["header_elapsed"] = round(now2 - t0, 4)
                        header_hex = hdr_buf[:consumed].hex()
                        report["header_hex"] = header_hex
                        hdr_parsed = True
                        hdr_buf = b""
                else:
                    frame_buf += chunk
        else:
            time.sleep(0.02)

        if hdr_parsed:
            while True:
                if len(frame_buf) < 12:
                    break
                ln, stamp = struct.unpack("<IQ", frame_buf[:12])
                if ln <= 0 or ln > MAX_UNIT:
                    report["errors"].append("bad frame length %d at elapsed %.3f" % (ln, elapsed))
                    frame_buf = b""
                    break
                if len(frame_buf) < 12 + ln:
                    break
                payload = frame_buf[12:12+ln]
                frame_buf = frame_buf[12+ln:]
                t = time.time()
                report["frames"] += 1
                report["bytes"] += len(payload)
                report["frames_bytes"].append(len(payload))
                if report["first_frame_elapsed"] is None:
                    report["first_frame_elapsed"] = round(t - t0, 4)
                report["last_frame_elapsed"] = round(t - t0, 4)
                nals = nal_types(payload)
                if 5 in nals or 19 in nals or 20 in nals:
                    report["keyframes"] += 1
                if report["strip_preview"] is None:
                    report["strip_preview"] = payload[:32].hex()
                recv_window.append((t, len(payload)))

    elapsed = time.time() - t0
    report["elapsed"] = round(elapsed, 4)
    try:
        sock.close()
    except OSError:
        pass
    if args.out:
        with open(args.out, "w", encoding="utf-8") as f:
            json.dump(report, f, ensure_ascii=False, indent=2)
    print(json.dumps({k: report[k] for k in ("frames","keyframes","bytes","header","header_elapsed","first_frame_elapsed","last_frame_elapsed","closed_by_peer","errors")}, ensure_ascii=False))

if __name__ == "__main__":
    main()
