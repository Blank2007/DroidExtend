"""Executable protocol freeze vectors for DroidExtend 2.4.9.

Pure standard library, no phone, no Windows desktop, no hardware.  Golden
bytes live in tests/fixtures/protocol/*.json and were produced by an
independent generator; these tests compare both the host implementation
(host/server.py, host/touch.py, host/clock.py) and the documented phone-side
behaviour against those goldens.

Run:
    python -B -m unittest tests.test_protocol_vectors -v
"""
import json
import math
import os
import socket
import struct
import sys
import threading
import time
import unittest
from unittest import mock

_ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
_HOST = os.path.join(_ROOT, "host")
if _HOST not in sys.path:
    sys.path.insert(0, _HOST)

import clock  # noqa: E402
import server  # noqa: E402
import touch  # noqa: E402

_FIX = os.path.join(_ROOT, "tests", "fixtures", "protocol")


def _load(name):
    with open(os.path.join(_FIX, name), "r", encoding="utf-8") as f:
        return json.load(f)


VIDEO = _load("video.json")
UPLINK = _load("uplink.json")
TOUCH = _load("touch.json")
CLOCK = _load("clock.json")


# --------------------------------------------------------------- reference
def s32(v):
    v &= 0xFFFFFFFF
    return v - (1 << 32) if v >= (1 << 31) else v


def s64(v):
    v &= 0xFFFFFFFFFFFFFFFF
    return v - (1 << 64) if v >= (1 << 63) else v


def java_round(x):
    """Java Math.round(double) -> long: floor(x + 0.5), 0 for NaN."""
    if math.isnan(x):
        return 0
    if math.isinf(x):
        return (1 << 62) if x > 0 else -(1 << 62)
    return int(math.floor(x + 0.5))


def clamp_ticks(v):
    if math.isnan(v):
        return 0
    if math.isinf(v):
        return 65535 if v > 0 else 0
    return max(0, min(65535, java_round(v * 65535.0)))


def ref_codec(note):
    text = note or ""
    return "hevc" if ("HEVC" in text or "x265" in text) else "h264"


def ref_header_dxs3(width, height, fps, stamp, note=""):
    raw = (note or "").encode("utf-8")[:255]
    return (b"DXS3" + struct.pack("<IIIQ", width, height, fps, stamp)
            + bytes([len(raw)]) + raw)


def ref_frame_header(length, stamp):
    return struct.pack("<IQ", length, stamp)


def ref_touch_rec(action, x, y, z):
    return struct.pack("<BHHI", action, x, y, z)


def ref_header(note):
    return b"" if note is None else note.encode("utf-8")


class PhoneError(Exception):
    def __init__(self, kind, error, detail=""):
        super().__init__(error)
        self.kind = kind
        self.error = error
        self.detail = detail


def ref_handshake_at(wire, pos=0):
    """Emulate the 2.4.9 phone handshake reader (StreamClient.connectAndStream)."""
    if len(wire) - pos < 4:
        raise PhoneError("eof", "eof", "short magic")
    magic = wire[pos:pos + 4]
    pos += 4
    if not (magic[0:1] == b"D" and magic[1:2] == b"X" and magic[2:3] == b"S"
            and magic[3:4] in (b"2", b"3")):
        raise PhoneError("bad_handshake", "bad handshake " + magic.decode("latin-1"), magic.hex())

    def rd4():
        nonlocal pos
        if len(wire) - pos < 4:
            raise PhoneError("eof", "eof", "short int")
        val = int.from_bytes(wire[pos:pos + 4], "little")
        pos += 4
        return val

    def rd8():
        nonlocal pos
        if len(wire) - pos < 8:
            raise PhoneError("eof", "eof", "short long")
        val = int.from_bytes(wire[pos:pos + 8], "little")
        pos += 8
        return val

    width = rd4()
    height = rd4()
    fps = rd4()
    stamp = rd8()
    note_raw = b""
    if magic == b"DXS3":
        if pos < len(wire):
            n = wire[pos]
            pos += 1
            if n > 0:
                if len(wire) - pos < n:
                    raise PhoneError("eof_exception", "EOFException", "truncated note")
                note_raw = wire[pos:pos + n]
                pos += n
    note = note_raw.decode("utf-8", "replace")
    return {
        "magic": magic.decode("ascii"),
        "width": width,
        "height": height,
        "fps": fps,
        "host_now_us": stamp,
        "host_now_us_signed": s64(stamp),
        "note_len": len(note_raw),
        "note_hex": note_raw.hex(),
        "note": note,
        "note_has_utf8_replacement": "\ufffd" in note,
        "codec": ref_codec(note),
    }, pos


def ref_decode_stream(wire):
    """Emulate StreamClient's handshake + frame loop; raise PhoneError like Java."""
    handshake, pos = ref_handshake_at(wire, 0)
    frames = []
    total = 0
    while pos < len(wire):
        if len(wire) - pos < 4:
            raise PhoneError("eof", "eof", "short frame length")
        length_raw = int.from_bytes(wire[pos:pos + 4], "little")
        pos += 4
        length = s32(length_raw)
        if length <= 0 or length > server.MAX_UNIT:
            raise PhoneError("bad_frame_length", "bad frame length %d" % length, str(length))
        if len(wire) - pos < 8:
            raise PhoneError("eof", "eof", "short frame stamp")
        stamp = int.from_bytes(wire[pos:pos + 8], "little")
        pos += 8
        if len(wire) - pos < length:
            raise PhoneError("eof_exception", "EOFException", "truncated frame payload")
        payload = wire[pos:pos + length]
        pos += length
        total += length + 12
        frames.append({
            "index": len(frames),
            "length": length,
            "payload_hex": payload.hex(),
            "stamp_us": stamp,
            "stamp_signed": s64(stamp),
        })
    if not frames:
        # After the handshake the Java loop always reads another 4-byte frame
        # length; a header with no bytes after it (e.g. DXS3 without the note
        # length byte) ends in IOException("eof").
        raise PhoneError("eof", "eof", "no frame length after handshake")
    handshake["frames"] = frames
    handshake["bytes_counted"] = total
    return handshake


class FakeConn(object):
    """Scripted socket: data / timeout / eof / oserror chunks for readers."""

    def __init__(self, chunks, on_recv=None):
        self.chunks = list(chunks)
        self.settimeouts = []
        self.recv_sizes = []
        self.closed = False
        self._pending = b""
        self._i = 0
        self.on_recv = on_recv

    def settimeout(self, value):
        self.settimeouts.append(value)

    def recv(self, n):
        self.recv_sizes.append(n)
        if not self._pending:
            if self._i >= len(self.chunks):
                raise AssertionError("FakeConn script exhausted")
            step = self.chunks[self._i]
            self._i += 1
            kind = step["kind"]
            if kind == "data":
                self._pending = bytes.fromhex(step["hex"])
                if not self._pending:
                    return b""
            elif kind == "timeout":
                raise socket.timeout("fake timeout")
            elif kind == "eof":
                return b""
            elif kind == "oserror":
                raise OSError("fake socket error")
            else:
                raise AssertionError("unknown chunk kind " + kind)
        out = self._pending[:n]
        self._pending = self._pending[n:]
        if self.on_recv is not None:
            self.on_recv(out)
        return out

    def close(self):
        self.closed = True


def wait_until(predicate, timeout=3.0, message="condition"):
    deadline = time.time() + timeout
    while time.time() < deadline:
        if predicate():
            return
        time.sleep(0.01)
    raise AssertionError("timed out waiting for " + message)


def recv_exact(sock, n):
    out = bytearray()
    while len(out) < n:
        chunk = sock.recv(n - len(out))
        if not chunk:
            raise AssertionError("socket closed after %d of %d bytes" % (len(out), n))
        out.extend(chunk)
    return bytes(out)


# ------------------------------------------------------- reference models
class RecordingInjector(object):
    def __init__(self):
        self.calls = []
        self.down_flag = False
        self.released_with = None

    def down(self, x, y):
        self.calls.append(["down", x, y])
        self.down_flag = True

    def move(self, x, y):
        self.calls.append(["move", x, y])

    def up(self, x, y):
        self.calls.append(["up", x, y])
        self.down_flag = False

    def right_click(self, x, y):
        self.calls.append(["right", x, y])

    def scroll(self, dx, dy):
        self.calls.append(["scroll", dx, dy])

    def release(self, why=""):
        self.released_with = why
        if not self.down_flag:
            return False
        self.down_flag = False
        self.calls.append(["release", why])
        return True

    def held_for(self):
        return 0.0

    def set_rect(self, rect):
        pass

    def set_device(self, device):
        pass


def make_touch(notices=None):
    logs = []
    fake = RecordingInjector()
    cb = (lambda code, msg: notices.append([code, msg])) if notices is not None else None
    srv = touch.TouchServer(port=0, log=logs.append, on_notice=cb, injector=fake)
    return srv, fake, logs, (notices if notices is not None else [])


class InputQueueModel(object):
    """Python model of android InputQueue.java (2.4.9), used as a test oracle."""

    MAX_EVENTS = 256
    DOWN, MOVE, UP, SCROLL, RCLICK, NOTICE = 1, 2, 3, 4, 5, 6

    def __init__(self):
        self.events = []
        self.move = None
        self.move_seq = 0
        self.seq_in = 0
        self.seq_out = 0
        self.last_x = 0
        self.last_y = 0
        self.last_move_at = 0
        self.pressed = False
        self.release_wanted = False
        self.dropped = 0
        self.merged = 0

    def add(self, action, x, y, z):
        self.last_x = x
        self.last_y = y
        rec = [action, x, y, z]
        if action == self.MOVE:
            if self.move is not None:
                self.merged += 1
            self.move = rec
            self.move_seq = self.seq_in
            return
        if len(self.events) >= self.MAX_EVENTS:
            self.dropped += len(self.events)
            self.events.clear()
            self.release_wanted = True
            self.pressed = False
        self.events.append([rec, self.seq_in])
        self.seq_in += 1
        if action == self.DOWN:
            self.pressed = True
        elif action == self.UP:
            self.pressed = False

    def size(self):
        return len(self.events) + (1 if self.move is not None else 0) + (1 if self.release_wanted else 0)

    def empty(self):
        return not self.events and self.move is None and not self.release_wanted

    def wait_ms(self, now, interval):
        if self.release_wanted or self.events:
            return 0
        if self.move is None:
            return 400
        left = interval - (now - self.last_move_at)
        return 1 if left < 1 else left

    def drain(self, now, interval):
        move_due = self.move is not None and now - self.last_move_at >= interval
        if not self.events and not move_due and not self.release_wanted:
            return None
        out = []
        if self.release_wanted:
            out.append([self.UP, self.last_x, self.last_y, 0])
            self.release_wanted = False
            self.pressed = False
        while self.events:
            rec, _seq = self.events.pop(0)
            if self.move is not None and self.move_seq <= self.seq_out:
                out.append(self.move)
                self.move = None
                self.last_move_at = now
            out.append(rec)
            self.seq_out += 1
        if self.move is not None and (move_due or out):
            out.append(self.move)
            self.move = None
            self.last_move_at = now
        return out if out else None

    def clear(self):
        self.events.clear()
        self.move = None
        self.release_wanted = False
        self.pressed = False


class StreamClockModel(object):
    """Single-controller clock model from StreamClient.java lines 433-604."""

    MIN = -9223372036854775808
    MAX = 9223372036854775807

    def __init__(self, skew=0.0):
        self.skew = float(skew)
        self.clock_fixed = False
        self.frames = 0
        self.bytes = 0
        self.lat_sum = 0
        self.lat_count = 0
        self.lat_min = None
        self.lat_min_all = None
        self.floor = None
        self.last_report = 0

    def observe(self, lat_us):
        self.frames += 1
        if -1000000 < lat_us < 5000000:
            self.lat_sum += max(lat_us, 0)
            self.lat_count += 1
            if lat_us > 0 and (self.lat_min is None or lat_us < self.lat_min):
                self.lat_min = lat_us
            if self.lat_min_all is None or lat_us < self.lat_min_all:
                self.lat_min_all = lat_us

    def _reset_all(self):
        self.lat_min_all = None
        self.floor = None
        self.lat_min = None
        self.lat_sum = 0
        self.lat_count = 0
        self.frames = 0
        self.bytes = 0
        self.last_report = 0

    def early_decision(self):
        if (not self.clock_fixed and self.frames > 0 and self.frames % 10 == 0
                and self.frames <= 120 and self.lat_min_all is not None
                and self.lat_min_all < -3000):
            return max(self.lat_min_all, -2000000)
        return None

    def maybe_early_fix(self):
        fix = self.early_decision()
        if fix is not None:
            self.skew += fix
            self.clock_fixed = True
            self._reset_all()
        return fix

    def report(self, now_ms):
        if now_ms - self.last_report < 2000:
            return None
        if self.lat_min_all is not None and self.lat_min_all < -3000:
            fix = max(self.lat_min_all, -2000000)
            self.skew += fix
            self.clock_fixed = True
            self._reset_all()
            self.last_report = now_ms
            return {"fixed": fix, "dxu1": None}
        excess = None
        drift_action = "none"
        if self.lat_min is not None:
            if self.floor is None:
                self.floor = self.lat_min
                drift_action = "set_floor"
            else:
                excess = self.lat_min - self.floor
                if abs(excess) > 1500:
                    self.floor = self.lat_min
                    drift_action = "reset_floor"
                elif abs(excess) > 50:
                    self.skew += excess
                    drift_action = "adjust"
        secs = max(now_ms - self.last_report, 1)
        # Caller is expected to have set frames/bytes/shown_delta/p50 through
        # the fields below before calling report; defaults keep it simple.
        self.frames = 0
        self.bytes = 0
        self.lat_sum = 0
        self.lat_count = 0
        self.lat_min = None
        self.last_report = now_ms
        return {"fixed": None, "excess": excess, "drift_action": drift_action, "secs": secs}


def drift_step(floor, lat_min):
    if lat_min is None:
        return {"action": "none", "excess_us": None, "new_floor_us": floor, "skew_delta_us": 0}
    if floor is None:
        return {"action": "set_floor", "excess_us": None, "new_floor_us": lat_min, "skew_delta_us": 0}
    excess = lat_min - floor
    if abs(excess) > 1500:
        return {"action": "reset_floor", "excess_us": excess, "new_floor_us": lat_min, "skew_delta_us": 0}
    if abs(excess) > 50:
        return {"action": "adjust", "excess_us": excess, "new_floor_us": floor, "skew_delta_us": excess}
    return {"action": "none", "excess_us": excess, "new_floor_us": floor, "skew_delta_us": 0}


def percentile_ms(values, p, fallback_shown_us=-1):
    n = min(len(values), 256)
    if n <= 0:
        return -1.0 if fallback_shown_us < 0 else fallback_shown_us / 1000.0
    a = sorted(values[:n])
    i = java_round((n - 1) * p / 100.0)
    i = max(0, min(n - 1, i))
    return a[i] / 1000.0


def shown_latency(host_stamp, recv_us, now_us):
    if host_stamp <= 0:
        return {"ignored": True}
    lat = now_us - host_stamp
    if lat > 10000000 or lat < -2000:
        return {"ignored": True}
    if lat < 0:
        lat = 0
    net = max(recv_us - host_stamp, 0)
    decode = max(now_us - recv_us, 0)
    return {
        "ignored": False,
        "shown_us": lat,
        "net_us": net,
        "decode_us": decode,
        "add_to_window": lat > 0,
    }


def dxu1_line(frames, bytes_, secs_ms, shown_delta, p50_ms, lat_sum, lat_count):
    secs = max(secs_ms, 1)
    stream_fps = java_round(frames * 1000.0 / secs)
    shown_fps = java_round(shown_delta * 1000.0 / secs)
    kbps = java_round(bytes_ * 8.0 / secs)
    if p50_ms >= 0:
        latency = p50_ms
    elif lat_count > 0:
        latency = lat_sum / float(lat_count) / 1000.0
    else:
        latency = -1.0
    return "DXU1 %d %d %d %d" % (stream_fps, shown_fps, kbps, java_round(max(latency, 0.0)))


# ============================================================== test cases
class FixtureAndConstantTests(unittest.TestCase):
    def test_fixtures_are_present_and_valid_json(self):
        for name in ("video.json", "uplink.json", "touch.json", "clock.json"):
            path = os.path.join(_FIX, name)
            self.assertTrue(os.path.isfile(path), path)
            with open(path, "rb") as f:
                raw = f.read()
            self.assertFalse(raw.startswith(b"\xef\xbb\xbf"))
            self.assertNotIn(b"\r", raw)
            json.loads(raw.decode("utf-8"))

    def test_video_protocol_constants(self):
        c = VIDEO["constants"]
        self.assertEqual(server.MAGIC, c["magic"].encode("ascii"))
        self.assertEqual(server.MAGIC, b"DXS3")
        self.assertEqual(server.HOST_PORT, c["host_port"])
        self.assertEqual(server.HOST_PORT, 27183)
        self.assertEqual(server.MAX_UNIT, c["max_unit"])
        self.assertEqual(server.HELLO_MAGIC, c["hello_magic"].encode("ascii"))
        self.assertEqual(server.HELLO_TIMEOUT, c["hello_timeout_s"])
        self.assertEqual(server.HELLO_LATE, c["hello_late_s"])
        self.assertEqual(server.HELLO_MAX, c["hello_max"])
        self.assertEqual(server.UP_MAGIC, b"DXU1")
        self.assertEqual(server.EVENT_MAGIC, b"DXL1")
        self.assertEqual(server.KEYFRAME_MAGIC, b"DXK1")
        self.assertEqual(server.PORTRAIT_MAGIC, b"DXP1")
        self.assertEqual(server.UPLINK_LINE_MAX, c["uplink_line_max"])
        self.assertEqual(server.UPLINK_POLL, c["uplink_poll_s"])
        self.assertEqual(struct.calcsize(c["header_fmt"]), c["header_fixed_size"])
        self.assertEqual(struct.calcsize("<4sIIIQ"), 24)
        self.assertEqual(c["header_fixed_size"], 24)
        self.assertEqual(c["frame_header_size"], 12)
        self.assertEqual(struct.calcsize(c["frame_header_fmt"]), c["frame_header_size"])
        self.assertEqual(struct.calcsize("<IQ"), 12)

    def test_touch_protocol_constants(self):
        c = TOUCH["constants"]
        self.assertEqual(touch.INPUT_PORT, c["input_port"])
        self.assertEqual(touch.INPUT_PORT, 27184)
        self.assertEqual(touch.REC.format, c["record_fmt"])
        self.assertEqual(touch.REC.size, c["record_size"])
        self.assertEqual(touch.REC.size, 9)
        actions = c["actions"]
        self.assertEqual(touch.DOWN, actions["DOWN"])
        self.assertEqual(touch.MOVE, actions["MOVE"])
        self.assertEqual(touch.UP, actions["UP"])
        self.assertEqual(touch.SCROLL, actions["SCROLL"])
        self.assertEqual(touch.RCLICK, actions["RCLICK"])
        self.assertEqual(touch.NOTICE, actions["NOTICE"])
        self.assertEqual(touch.SCREEN_OFF, c["notice_codes"]["SCREEN_OFF"])
        self.assertEqual(touch.SCREEN_ON, c["notice_codes"]["SCREEN_ON"])
        self.assertEqual(touch.APP_GONE, c["notice_codes"]["APP_GONE"])
        for code, text in touch.NOTICE_TEXT.items():
            self.assertEqual(text, c["notice_text"][str(code)])
        self.assertEqual(touch.WHEEL_DELTA, c["wheel_delta"])
        self.assertEqual(touch.WHEEL_DELTA, 120)
        self.assertEqual(touch.STUCK_AFTER, c["stuck_after_s"])
        self.assertEqual(touch.DOUBLE_CLICK_SLOP, c["double_click_slop"])
        self.assertAlmostEqual(touch.CLICK_SLOP_TICKS, c["click_slop_ticks"], places=9)
        self.assertEqual(touch.DOUBLE_CLICK_FALLBACK, c["double_click_fallback_s"])

    def test_clock_constants_and_monotonic_source(self):
        c = CLOCK["constants"]
        self.assertEqual(c["stale_skip_us"], 120000)
        self.assertEqual(c["drift_min_us"], 50)
        self.assertEqual(c["drift_cap_us"], 1500)
        t0 = time.monotonic() * 1000000
        u = clock.now_us()
        t1 = time.monotonic() * 1000000
        self.assertIsInstance(u, int)
        self.assertGreaterEqual(u, t0 - 1000)
        self.assertLessEqual(u, t1 + 1000)
        self.assertGreaterEqual(clock.now_us(), u)


class VideoHandshakeTests(unittest.TestCase):
    def test_dxs3_header_golden_bytes_from_host(self):
        for v in VIDEO["header_vectors"]:
            with self.subTest(vector=v["id"]):
                with mock.patch.object(server, "_now_us", return_value=v["host_now_us"]):
                    wire = server.header(v["width"], v["height"], v["fps"], v["note"])
                golden = bytes.fromhex(v["header_hex"])
                self.assertEqual(wire, golden)
                self.assertEqual(len(wire), v["header_len"])
                self.assertEqual(wire[:24], struct.pack(
                    "<4sIIIQ", b"DXS3", v["width"], v["height"], v["fps"], v["host_now_us"]))
                self.assertEqual(wire[24], v["note_len"])
                self.assertEqual(wire[25:], bytes.fromhex(v["note_bytes_hex"]))
                self.assertLessEqual(v["note_len"], 255)
                self.assertEqual(ref_handshake_at(wire)[0], v["phone"])

    def test_note_truncation_is_byte_based_not_character_based(self):
        v = next(x for x in VIDEO["header_vectors"] if x["id"] == "ascii-256-truncated")
        self.assertEqual(v["note_len"], 255)
        self.assertEqual(len(v["note"]), 256)
        v = next(x for x in VIDEO["header_vectors"] if x["id"] == "utf8-85-cjk-clean")
        self.assertEqual(v["note_len"], 255)
        self.assertFalse(v["phone"]["note_has_utf8_replacement"])
        v = next(x for x in VIDEO["header_vectors"] if x["id"] == "utf8-split-codepoint")
        self.assertEqual(v["note_len"], 255)
        self.assertTrue(v["phone"]["note_has_utf8_replacement"])
        self.assertIn("\ufffd", v["phone"]["note"])

    def test_dxs3_note_can_cut_a_codec_marker(self):
        cut = next(x for x in VIDEO["header_vectors"] if x["id"] == "codec-marker-cut")
        fits = next(x for x in VIDEO["header_vectors"] if x["id"] == "codec-marker-fits")
        self.assertEqual(cut["note_len"], 255)
        self.assertEqual(cut["phone"]["codec"], "h264")
        self.assertEqual(fits["note_len"], 255)
        self.assertEqual(fits["phone"]["codec"], "hevc")

    def test_host_header_accepts_none_and_default_note(self):
        with mock.patch.object(server, "_now_us", return_value=7):
            self.assertEqual(server.header(1, 2, 3), server.header(1, 2, 3, ""))
            self.assertEqual(server.header(1, 2, 3, None), server.header(1, 2, 3, ""))

    def test_dxs2_is_24_bytes_without_note(self):
        for v in VIDEO["dxs2_vectors"]:
            with self.subTest(vector=v["id"]):
                wire = bytes.fromhex(v["wire_hex"])
                self.assertEqual(len(wire), 24)
                self.assertEqual(wire[:4], b"DXS2")
                got, pos = ref_handshake_at(wire, 0)
                self.assertEqual(pos, 24)
                for key, expected in v["phone"].items():
                    self.assertEqual(got[key], expected, key)

    def test_phone_rejects_legacy_and_unknown_magic(self):
        for v in VIDEO["bad_stream_vectors"]:
            if v["error_kind"] != "bad_handshake":
                continue
            with self.subTest(vector=v["id"]):
                with self.assertRaises(PhoneError) as ctx:
                    ref_decode_stream(bytes.fromhex(v["wire_hex"]))
                self.assertEqual(ctx.exception.kind, "bad_handshake")
                self.assertEqual(ctx.exception.error, v["error"])

    def test_codec_marker_detection_golden(self):
        for v in VIDEO["codec_vectors"]:
            with self.subTest(vector=v["id"]):
                self.assertEqual(ref_codec(v["note"]), v["codec"])
                # Same note after the host's 255-byte wire truncation must agree
                # with what the phone receives over DXS3.
                wire = ref_header_dxs3(1920, 1080, 60, 0, v["note"])
                got, _ = ref_handshake_at(wire, 0)
                self.assertEqual(got["codec"], v["codec"])


class FrameHeaderTests(unittest.TestCase):
    def test_frame_header_golden_from_struct(self):
        for v in VIDEO["frame_header_vectors"]:
            with self.subTest(vector=v["id"]):
                wire = struct.pack("<IQ", v["length"], v["stamp_us"])
                self.assertEqual(wire, bytes.fromhex(v["header_hex"]))
                self.assertEqual(len(wire), 12)

    def test_phone_length_check_matches_vectors(self):
        for v in VIDEO["frame_header_vectors"]:
            with self.subTest(vector=v["id"]):
                p = v["phone"]
                length = s32(v["length"])
                self.assertEqual(length, p["length_signed"])
                if 0 < length <= server.MAX_UNIT:
                    self.assertTrue(p["accepted"])
                    self.assertNotIn("error", p)
                    self.assertEqual(p["consumed_prefix_bytes"], 12)
                else:
                    self.assertFalse(p["accepted"])
                    self.assertEqual(p["error"], "bad frame length %d" % length)
                    self.assertEqual(p["consumed_prefix_bytes"], 4)
                self.assertEqual(s64(v["stamp_us"]), p["stamp_signed"])

    def test_frame_vectors_roundtrip_through_ref_stream(self):
        for v in VIDEO["frame_header_vectors"]:
            if not v["phone"]["accepted"]:
                continue
            with self.subTest(vector=v["id"]):
                payload = b"\x00\x00\x01\x41" * 3 if v["length"] == 12 else b"\xab"
                if v["length"] == 1:
                    payload = b"\xab"
                elif v["length"] != 12:
                    continue
                wire = ref_header_dxs3(1920, 1080, 60, 0, "") + bytes.fromhex(v["header_hex"]) + payload
                got = ref_decode_stream(wire)
                self.assertEqual(got["frames"][0]["length"], v["length"])
                self.assertEqual(got["frames"][0]["stamp_us"], v["stamp_us"])

    def test_host_put_writes_golden_frame_wire(self):
        srv = server.StreamServer(port=0)
        sent = []
        srv.conn = object()
        srv._write = lambda conn, payload: sent.append(bytes(payload)) or True
        payloads = [b"\x00\x00\x00\x01\x65\xaa", b"\x00\x00\x01\x41"]
        stamps = [1111111, 2 ** 64 - 1]
        srv.put([(payloads[0], True, stamps[0]), (payloads[1], False, stamps[1])])
        self.assertEqual(sent, [ref_frame_header(len(p), s) + p for p, s in zip(payloads, stamps)])
        self.assertEqual(srv.stats["sent"], 2)
        self.assertEqual(srv.stats["bytes"], len(payloads[0]) + len(payloads[1]))

    def test_host_put_default_timestamp_and_zero_timestamp(self):
        srv = server.StreamServer(port=0)
        sent = []
        srv.conn = object()
        srv._write = lambda conn, payload: sent.append(bytes(payload)) or True
        with mock.patch.object(server, "_now_us", return_value=424242):
            srv.put([(b"abc", False)])
        self.assertEqual(sent[-1], ref_frame_header(3, 424242) + b"abc")
        srv.put([(b"z", False, 0)])
        self.assertEqual(sent[-1], ref_frame_header(1, 0) + b"z")

    def test_host_put_accepts_zero_length_and_oversize_that_phone_rejects(self):
        srv = server.StreamServer(port=0)
        sent = []
        srv.conn = object()
        srv._write = lambda conn, payload: sent.append(bytes(payload)) or True
        srv.put([(b"", True, 5)])
        self.assertEqual(sent[-1], ref_frame_header(0, 5))
        with self.assertRaises(PhoneError) as ctx:
            ref_decode_stream(ref_header_dxs3(1920, 1080, 60, 0, "") + sent[-1])
        self.assertEqual(ctx.exception.error, "bad frame length 0")
        oversize = b"x" * (server.MAX_UNIT + 1)
        sent.clear()
        srv.put([(oversize, True, 6)])
        self.assertEqual(len(sent[-1]), 12 + server.MAX_UNIT + 1)

    def test_host_put_empty_and_disconnected_are_noops(self):
        srv = server.StreamServer(port=0)
        srv.conn = None
        srv.put([(b"x", True, 1)])
        self.assertEqual(srv.stats["sent"], 0)
        srv.conn = object()
        srv.put([])
        self.assertEqual(srv.stats["sent"], 0)

    def test_host_put_write_failure_drops_client(self):
        logs = []
        srv = server.StreamServer(port=0, log=logs.append)
        srv.conn = object()
        srv._write = lambda conn, payload: False
        srv.put([(b"x", True, 1)])
        self.assertIsNone(srv.conn)
        self.assertEqual(srv.stats["sent"], 0)
        self.assertTrue(any("手机停止接收数据" in line for line in logs))


class VideoStreamTests(unittest.TestCase):
    def test_valid_stream_vectors_decode_phone_side(self):
        for v in VIDEO["stream_vectors"]:
            with self.subTest(vector=v["id"]):
                got = ref_decode_stream(bytes.fromhex(v["wire_hex"]))
                expected = v["phone"]
                for key in ("magic", "width", "height", "fps", "host_now_us",
                            "host_now_us_signed", "note", "codec", "frames",
                            "bytes_counted"):
                    self.assertEqual(got[key], expected[key], key)

    def test_bad_stream_vectors_raise_expected_phone_error(self):
        for v in VIDEO["bad_stream_vectors"]:
            with self.subTest(vector=v["id"]):
                wire = bytes.fromhex(v["wire_hex"])
                with self.assertRaises(PhoneError) as ctx:
                    ref_decode_stream(wire)
                self.assertEqual(ctx.exception.kind, v["error_kind"])
                self.assertEqual(ctx.exception.error, v["error"])
                self.assertIsNone(ctx.exception.__cause__)

    def test_stream_vectors_match_host_wire_format(self):
        # Rebuild the first DXS3 stream from host pieces: ref header + frame
        # header + payload, and confirm it matches the golden wire byte for byte.
        for v in VIDEO["stream_vectors"]:
            if not v["id"].startswith("dxs3-"):
                continue
            with self.subTest(vector=v["id"]):
                p = v["phone"]
                wire = ref_header_dxs3(p["width"], p["height"], p["fps"],
                                       p["host_now_us"], p["note"])
                # Re-encode note: stream vectors stored note decoded; for valid
                # UTF-8 notes (all dxs3 cases) re-encoding is exact.  Empty
                # note trivially matches.
                for fr in p["frames"]:
                    wire += ref_frame_header(fr["length"], fr["stamp_us"]) + bytes.fromhex(fr["payload_hex"])
                self.assertEqual(wire.hex(), v["wire_hex"])


class UplinkLineTests(unittest.TestCase):
    def test_parse_hello_vectors(self):
        for v in UPLINK["hello_vectors"]:
            with self.subTest(vector=v["id"]):
                raw = bytes.fromhex(v["raw_hex"])
                self.assertEqual(server.StreamServer._parse_hello(raw), v["expected_hz"])

    def test_parse_hello_non_finite_raises_overflow(self):
        for v in UPLINK["hello_overflow_vectors"]:
            with self.subTest(vector=v["id"]):
                with self.assertRaises(OverflowError):
                    server.StreamServer._parse_hello(bytes.fromhex(v["raw_hex"]))

    def test_parse_stats_vectors(self):
        for v in UPLINK["stats_vectors"]:
            with self.subTest(vector=v["id"]):
                raw = bytes.fromhex(v["line_hex"])
                if v["exception"]:
                    with self.assertRaises(OverflowError):
                        server.StreamServer._parse_stats(raw)
                else:
                    self.assertEqual(server.StreamServer._parse_stats(raw), v["expected"])

    def test_handle_uplink_line_effects(self):
        for v in UPLINK["effect_vectors"]:
            with self.subTest(vector=v["id"]):
                logs = []
                kf_calls = []
                initial = v["initial"]

                def on_kf():
                    kf_calls.append(1)
                    if initial.get("raise_keyframe"):
                        raise RuntimeError("callback exploded")

                srv = server.StreamServer(port=0, log=logs.append, on_keyframe_request=on_kf)
                srv.client_hz = initial["client_hz"]
                srv.client_portrait = initial["client_portrait"]
                srv.client_stats = initial["stats"]
                srv.client_stats_at = 123.0 if initial["stats"] is not None else 0.0
                srv.keyframe_requests = initial["keyframe_requests"]
                raw = bytes.fromhex(v["line_hex"])
                if v["exception"]:
                    with self.assertRaises(OverflowError):
                        srv._handle_uplink_line(raw)
                    self.assertEqual(kf_calls, [])
                    continue
                srv._handle_uplink_line(raw)
                exp = v["expected"]
                self.assertEqual(srv.client_hz, exp["client_hz"])
                self.assertEqual(srv.client_portrait, exp["client_portrait"])
                self.assertEqual(srv.client_stats, exp["stats"])
                self.assertEqual(srv.keyframe_requests, exp["keyframe_requests"])
                self.assertEqual(len(kf_calls), exp["keyframe_calls"])
                if exp["stats"] is None:
                    self.assertEqual(srv.client_stats_at, 0.0)
                elif initial["stats"] is None:
                    self.assertGreater(srv.client_stats_at, 0.0)
                else:
                    self.assertEqual(srv.client_stats_at, 123.0)
                if v["log_contains"] is None:
                    self.assertEqual(logs, [])
                else:
                    self.assertTrue(any(v["log_contains"] in line for line in logs),
                                    (v["id"], logs))

    def test_phone_emission_bytes(self):
        for v in UPLINK["phone_messages"]:
            with self.subTest(vector=v["id"]):
                hello = ("DXH1 %d\n" % v["panel_hz"]).encode("ascii") if v["hello_sent"] else b""
                facing = ("DXP1 %d\n" % v["portrait"]).encode("ascii")
                self.assertEqual(hello.hex(), v["hello_hex"])
                self.assertEqual(facing.hex(), v["facing_hex"])
                self.assertEqual((hello + facing).hex(), v["before_handshake_hex"])
                self.assertEqual((hello + facing).hex(), v["after_handshake_hex"])


class UplinkReaderTests(unittest.TestCase):
    def test_read_hello_scripted(self):
        for v in UPLINK["read_hello_vectors"]:
            with self.subTest(vector=v["id"]):
                logs = []
                srv = server.StreamServer(port=0, log=logs.append)
                conn = FakeConn(v["chunks"])
                hz, leftover = srv._read_hello(conn, timeout=server.HELLO_TIMEOUT)
                self.assertEqual(hz, v["expected_hz"])
                self.assertEqual(leftover.hex(), v["expected_leftover_hex"])
                self.assertEqual(conn.settimeouts, [server.HELLO_TIMEOUT, None])
                self.assertEqual(conn.recv_sizes, v["expected_recv_sizes"])
                expected_logs = ["手机面板刷新率 %dHz" % hz] if hz else []
                self.assertEqual(logs, expected_logs)

    def test_read_hello_default_timeout_is_hello_timeout(self):
        srv = server.StreamServer(port=0)
        conn = FakeConn([{"kind": "timeout"}])
        hz, buf = srv._read_hello(conn)
        self.assertEqual((hz, buf), (0, b""))
        self.assertEqual(conn.settimeouts, [server.HELLO_TIMEOUT, None])

    def test_read_uplink_scripted(self):
        for v in UPLINK["read_uplink_vectors"]:
            with self.subTest(vector=v["id"]):
                logs = []
                kf_calls = []

                def on_kf():
                    kf_calls.append(1)

                srv = server.StreamServer(port=0, log=logs.append, on_keyframe_request=on_kf)
                srv.conn = FakeConn(v["chunks"])
                srv.client_hz = v["initial_client_hz"]
                srv.client_portrait = v["initial_portrait"]
                srv.client_stats = v["initial_stats"]
                if v["initial_stats"] is not None:
                    srv.client_stats_at = 123.0
                srv.keyframe_requests = v["initial_keyframe_requests"]
                initial_buf = bytes.fromhex(v["initial_buf_hex"])
                if v["exception"]:
                    with self.assertRaises(OverflowError):
                        srv._read_uplink(srv.conn, initial_buf, v["initial_need_hello"])
                else:
                    srv._read_uplink(srv.conn, initial_buf, v["initial_need_hello"])
                    exp = v["expected"]
                    self.assertEqual(srv.client_hz, exp["client_hz"])
                    self.assertEqual(srv.client_portrait, exp["portrait"])
                    self.assertEqual(srv.client_stats, exp["stats"])
                    self.assertEqual(srv.keyframe_requests, exp["keyframe_requests"])
                    self.assertEqual(len(kf_calls), exp["keyframe_requests"] - v["initial_keyframe_requests"])
                    if exp["stats"] is not None:
                        self.assertGreater(srv.client_stats_at, 0.0)
                    for needle in v["logs_contains"]:
                        self.assertTrue(any(needle in line for line in logs),
                                        (v["id"], needle, logs))
                self.assertEqual(srv.conn.settimeouts, v["settimeout_calls"])

    def test_read_uplink_stops_when_conn_replaced_or_stopped(self):
        srv = server.StreamServer(port=0)
        fake = FakeConn([{"kind": "data", "hex": b"DXK1\n".hex()}])
        other = object()
        srv.conn = other
        srv._read_uplink(fake, b"", False)
        self.assertEqual(fake.recv_sizes, [])
        self.assertEqual(fake.settimeouts, [server.UPLINK_POLL, None])
        self.assertEqual(srv.keyframe_requests, 0)

        srv2 = server.StreamServer(port=0)
        srv2._stop.set()
        fake2 = FakeConn([{"kind": "data", "hex": b"DXK1\n".hex()}])
        srv2.conn = fake2
        srv2._read_uplink(fake2, b"", False)
        self.assertEqual(fake2.recv_sizes, [])
        self.assertEqual(srv2.keyframe_requests, 0)

    def test_read_uplink_replacement_after_recv_stops_loop(self):
        srv = server.StreamServer(port=0)
        other = object()
        fake = FakeConn([{"kind": "data", "hex": b"DXU1 120 120 15000 13\n".hex()}])
        srv.conn = fake

        def on_recv(_chunk):
            srv.conn = other

        fake.on_recv = on_recv
        srv._read_uplink(fake, b"", False)
        self.assertEqual(srv.client_stats, {"recv_fps": 120, "shown_fps": 120,
                                            "kbps": 15000, "latency_ms": 13})
        self.assertEqual(fake.settimeouts, [server.UPLINK_POLL, None])


class VideoServerLoopbackTests(unittest.TestCase):
    def test_handshake_uplink_frames_and_reconnect(self):
        probe = socket.socket()
        probe.bind(("127.0.0.1", 0))
        port = probe.getsockname()[1]
        probe.close()

        logs = []
        client_addrs = []
        client_evt = threading.Event()
        kf_evt = threading.Event()
        note = "NVENC HEVC VBR Q20 · 40Mbps"
        srv = server.StreamServer(port=port, log=logs.append,
                                  on_client=None, on_keyframe_request=kf_evt.set)

        def on_client(addr):
            client_addrs.append(addr)
            srv.send_header(1920, 1080, 120, note)
            client_evt.set()

        srv.on_client = on_client
        srv.start()
        phone = None
        phone2 = None
        try:
            phone = socket.create_connection(("127.0.0.1", port), timeout=3)
            phone.settimeout(3)
            with mock.patch.object(server, "_now_us", return_value=123456789012345):
                phone.sendall(b"DXH1 120\nDXP1 1\n")
                self.assertTrue(client_evt.wait(3), "on_client not called")
                header = recv_exact(phone, 25 + len(note.encode("utf-8")))
            self.assertEqual(header, ref_header_dxs3(1920, 1080, 120, 123456789012345, note))
            hs, _ = ref_handshake_at(header, 0)
            self.assertEqual(hs["codec"], "hevc")
            self.assertEqual(srv.client_hz, 120)

            phone.sendall(b"DXU1 120 120 15000 13\n")
            wait_until(lambda: srv.client_stats is not None and srv.client_portrait is True,
                       message="DXU1 + leftover DXP1")
            self.assertEqual(srv.client_stats, {"recv_fps": 120, "shown_fps": 120,
                                                "kbps": 15000, "latency_ms": 13})
            self.assertTrue(any("手机方向: 竖屏" in line for line in logs))

            phone.sendall(b"DXK1\n")
            self.assertTrue(kf_evt.wait(3), "keyframe callback not called")
            self.assertEqual(srv.keyframe_requests, 1)

            phone.sendall(b"DXL1 hello from phone\n")
            wait_until(lambda: any("手机: hello from phone" in line for line in logs),
                       message="DXL1 log")

            p1 = b"\x00\x00\x00\x01\x65\xaa"
            p2 = b"\x00\x00\x01\x41"
            srv.put([(p1, True, 1111111), (p2, False, 1111222)])
            frame_wire = recv_exact(phone, 12 + len(p1) + 12 + len(p2))
            expected = (ref_frame_header(len(p1), 1111111) + p1
                        + ref_frame_header(len(p2), 1111222) + p2)
            self.assertEqual(frame_wire, expected)

            phone2 = socket.create_connection(("127.0.0.1", port), timeout=3)
            phone2.settimeout(3)
            client_evt.clear()
            with mock.patch.object(server, "_now_us", return_value=999):
                phone2.sendall(b"DXH1 90\n")
                self.assertTrue(client_evt.wait(3), "on_client not called for reconnect")
                header2 = recv_exact(phone2, 25 + len(note.encode("utf-8")))
            self.assertEqual(ref_handshake_at(header2, 0)[0]["host_now_us"], 999)
            self.assertEqual(len(client_addrs), 2)
            wait_until(lambda: srv.client_hz == 90, message="reconnect hello")
            self.assertIsNone(srv.client_portrait, "client_portrait must reset on new accept")
            self.assertTrue(any("上一路连接已断开，接受新连接" in line for line in logs))
        finally:
            if phone is not None:
                try:
                    phone.close()
                except OSError:
                    pass
            if phone2 is not None:
                try:
                    phone2.close()
                except OSError:
                    pass
            srv.stop()


class TouchRecordTests(unittest.TestCase):
    def test_record_golden_for_all_actions(self):
        for v in TOUCH["record_vectors"]:
            with self.subTest(vector=v["id"]):
                wire = bytes.fromhex(v["hex"])
                self.assertEqual(len(wire), touch.REC.size)
                self.assertEqual(wire, ref_touch_rec(v["action"], v["x"], v["y"], v["z"]))
                self.assertEqual(touch.REC.unpack(wire), (v["action"], v["x"], v["y"], v["z"]))
                self.assertEqual(touch.REC.pack(v["action"], v["x"], v["y"], v["z"]), wire)

    def test_record_pack_rejects_out_of_range_values(self):
        bad = [
            (256, 0, 0, 0),
            (-1, 0, 0, 0),
            (1, 65536, 0, 0),
            (1, -1, 0, 0),
            (1, 0, 65536, 0),
            (1, 0, 0, 1 << 32),
            (1, 0, 0, -1),
        ]
        for args in bad:
            with self.subTest(args=args):
                with self.assertRaises(struct.error):
                    touch.REC.pack(*args)

    def test_scroll_vectors_clamp_encode_decode_roundtrip(self):
        for v in TOUCH["scroll_vectors"]:
            with self.subTest(vector=v["id"]):
                ix = max(-32768, min(32767, int(v["dx"])))
                iy = max(-32768, min(32767, int(v["dy"])))
                self.assertEqual(ix, v["int_dx"])
                self.assertEqual(iy, v["int_dy"])
                z = (ix & 0xFFFF) | ((iy & 0xFFFF) << 16)
                self.assertEqual(z, v["z"])
                wire = ref_touch_rec(touch.SCROLL, 0, 0, z)
                self.assertEqual(wire.hex(), v["hex"])
                self.assertEqual(touch.REC.unpack(wire), (4, 0, 0, z))
                srv, fake, _logs, _notices = make_touch()
                srv._apply_all([touch.REC.unpack(wire)])
                self.assertEqual(fake.calls, [["scroll", v["host_decode"]["dx"],
                                               v["host_decode"]["dy"]]])
                self.assertEqual(v["host_decode"]["dx"], ix)
                self.assertEqual(v["host_decode"]["dy"], iy)

    def test_scroll_z_sign_roundtrip_exhaustive_edges(self):
        edges = [-32768, -32767, -256, -129, -121, -120, -1, 0, 1, 120, 240, 255, 256,
                 32766, 32767]
        for dx in edges:
            for dy in edges:
                z = (dx & 0xFFFF) | ((dy & 0xFFFF) << 16)
                srv, fake, _logs, _notices = make_touch()
                srv._apply_all([(touch.SCROLL, 0, 0, z)])
                self.assertEqual(fake.calls, [["scroll", dx, dy]], (dx, dy, z))

    def test_scroll_sign_example_from_research(self):
        # dx=-120, dy=240 -> z=0x00F0FF88, LE bytes 88 ff f0 00 after action/x/y.
        wire = ref_touch_rec(4, 0, 0, 0x00F0FF88)
        self.assertEqual(wire.hex(), "040000000088fff000")
        self.assertEqual(wire, bytes.fromhex("040000000088fff000"))

    def test_notice_vectors_text_and_callback(self):
        for v in TOUCH["notice_vectors"]:
            with self.subTest(vector=v["id"]):
                srv, fake, logs, notices = make_touch(notices=[])
                srv._apply_all([touch.REC.unpack(bytes.fromhex(v["hex"]))])
                self.assertEqual(fake.calls, [])
                self.assertEqual(logs, [v["expected_text"]])
                self.assertEqual(notices, [[v["code"], v["expected_text"]]])
                self.assertEqual(srv.stats["notices"], 1)
                self.assertEqual(srv.stats["events"], 1)

    def test_notice_callback_exception_is_swallowed(self):
        srv, fake, logs, _notices = make_touch()
        srv.on_notice = lambda code, msg: (_ for _ in ()).throw(RuntimeError("boom"))
        srv._apply_all([(touch.NOTICE, touch.SCREEN_OFF, 0, 0)])
        self.assertEqual(srv.stats["notices"], 1)
        self.assertIn(touch.NOTICE_TEXT[touch.SCREEN_OFF], logs)

    def test_coordinate_vectors_java_rounding_and_clamp(self):
        specials = {"NaN": float("nan"), "Infinity": float("inf"), "-Infinity": float("-inf")}
        for v in TOUCH["coordinate_vectors"]:
            with self.subTest(vector=v["id"]):
                inp = v["input"]
                raw = specials[inp["value"]] if inp["kind"] == "special" else inp["value"]
                self.assertEqual(clamp_ticks(raw), v["expected_ticks"])
        # Java Math.round(32767.5) == 32768, Python round(32767.5) == 32768;
        # the divergence case is the exact tick 0.5: Java 1, Python 0.
        self.assertEqual(clamp_ticks(0.5 / 65535.0), 1)
        self.assertEqual(round(0.5), 0)
        self.assertEqual(clamp_ticks(2.5 / 65535.0), 3)
        self.assertEqual(round(2.5), 2)

    def test_desktop_mapping_vectors(self):
        for v in TOUCH["desktop_mapping_vectors"]:
            with self.subTest(vector=v["id"]):
                desk = v["desktop"]
                rect = v["rect"]
                x = rect["left"] + v["nx"] / 65535.0 * max(rect["width"] - 1, 1)
                y = rect["top"] + v["ny"] / 65535.0 * max(rect["height"] - 1, 1)
                ax = int(round((x - desk["left"]) * 65535.0 / max(desk["width"] - 1, 1)))
                ay = int(round((y - desk["top"]) * 65535.0 / max(desk["height"] - 1, 1)))
                ax = max(0, min(65535, ax))
                ay = max(0, min(65535, ay))
                self.assertAlmostEqual(x, v["screen_x"], places=9)
                self.assertAlmostEqual(y, v["screen_y"], places=9)
                self.assertEqual(ax, v["abs_x"])
                self.assertEqual(ay, v["abs_y"])

    def test_injector_scroll_translation_vectors(self):
        saved_send = touch._send
        try:
            for v in TOUCH["injector_scroll_vectors"]:
                with self.subTest(vector=v["id"]):
                    inj = object.__new__(touch.Injector)
                    inj._down = False
                    inj._down_at = 0.0
                    inj._wheel = 0.0
                    inj._hwheel = 0.0
                    inj.log = lambda m: None
                    sent = []

                    def fake_send(flags, dx=0, dy=0, data=0):
                        kind = "wheel" if flags == touch.MOUSEEVENTF_WHEEL else (
                            "hwheel" if flags == touch.MOUSEEVENTF_HWHEEL else "other")
                        sent.append({
                            "kind": kind,
                            "data_u32": data & 0xFFFFFFFF,
                            "data_signed": struct.unpack("<i", struct.pack("<I", data & 0xFFFFFFFF))[0],
                        })
                        return 1

                    touch._send = fake_send
                    per_call = []
                    for call in v["calls"]:
                        before = len(sent)
                        inj.scroll(call["dx"], call["dy"])
                        per_call.append(sent[before:])
                    self.assertEqual(per_call, v["expected_send"])
                    self.assertAlmostEqual(inj._wheel, v["wheel_left"], places=9)
                    self.assertAlmostEqual(inj._hwheel, v["hwheel_left"], places=9)
        finally:
            touch._send = saved_send

    def test_injector_scroll_ignores_drag_and_releases_stuck_hold(self):
        saved_send = touch._send
        try:
            sent = []

            def fake_send(flags, dx=0, dy=0, data=0):
                sent.append((flags, data & 0xFFFFFFFF))
                return 1

            touch._send = fake_send
            inj = object.__new__(touch.Injector)
            inj._down = True
            inj._down_at = time.monotonic()
            inj._wheel = 0.0
            inj._hwheel = 0.0
            inj.log = lambda m: None
            self.assertEqual(inj.scroll(0, 40), 0)
            self.assertEqual(sent, [], "a scroll during a drag must be ignored")

            inj._down = True
            inj._down_at = time.monotonic() - touch.STUCK_AFTER - 1.0
            self.assertEqual(inj.scroll(0, 40), 1)
            self.assertEqual([f for f, _d in sent],
                             [touch.MOUSEEVENTF_LEFTUP, touch.MOUSEEVENTF_WHEEL])
            self.assertEqual(sent[1][1], touch.WHEEL_DELTA)
            self.assertFalse(inj._down)
        finally:
            touch._send = saved_send


class TouchStreamTests(unittest.TestCase):
    def test_touch_read_stream_vectors(self):
        for v in TOUCH["stream_vectors"]:
            with self.subTest(vector=v["id"]):
                notices = []
                srv, fake, logs, notices = make_touch(notices)
                conn = FakeConn(v["chunks"])
                srv._read(conn)
                self.assertEqual(fake.calls, v["expected_calls"])
                self.assertEqual(fake.released_with, v["released_with"])
                self.assertTrue(conn.closed)
                self.assertEqual(conn.settimeouts, [1.0])
                self.assertEqual(conn.recv_sizes[0], 4096)
                if v["expected_stats"] is not None:
                    for key, expected in v["expected_stats"].items():
                        self.assertEqual(srv.stats[key], expected, key)
                expected_notices = [tuple(item) for item in v["expected_notices"]]
                self.assertEqual([tuple(item) for item in notices], expected_notices)
                for needle in v["logs_contains"]:
                    self.assertTrue(any(needle in line for line in logs),
                                    (v["id"], needle, logs))

    def test_read_timeout_does_not_end_connection(self):
        srv, fake, logs, _notices = make_touch()
        conn = FakeConn([{"kind": "timeout"}, {"kind": "timeout"},
                         {"kind": "data", "hex": touch.REC.pack(touch.DOWN, 7, 8, 0).hex()},
                         {"kind": "eof"}])
        srv._read(conn)
        self.assertEqual(fake.calls, [["down", 7, 8], ["release", "手机断开"]])
        self.assertEqual(conn.recv_sizes, [4096, 4096, 4096, 4096])

    def test_many_bad_records_are_ignored_without_injection(self):
        srv, fake, logs, notices = make_touch(notices=[])
        wire = b"".join(ref_touch_rec(a, 10, 20, 30) for a in (0, 7, 8, 99, 255))
        conn = FakeConn([{"kind": "data", "hex": wire.hex()}, {"kind": "eof"}])
        srv._read(conn)
        self.assertEqual(fake.calls, [])
        self.assertEqual(notices, [])
        self.assertEqual(srv.stats["events"], 5)
        self.assertEqual(srv.stats["received"], 5)
        self.assertEqual(srv.stats["merged"], 0)
        self.assertIn("触摸通道已断开", logs)


class InputQueueModelTests(unittest.TestCase):
    def _run_ops(self, vector):
        q = InputQueueModel()

        def run(op):
            kind = op["op"]
            if kind == "repeat":
                for _ in range(op["count"]):
                    for sub in op["do"]:
                        run(sub)
            elif kind == "add":
                q.add(op["action"], op["x"], op["y"], op["z"])
            elif kind == "drain":
                got = q.drain(op["now"], op["interval"])
                expected = op["expect"]
                if expected is not None:
                    expected = [list(rec) for rec in expected]
                self.assertEqual(got, expected, (vector["id"], op))
            elif kind == "waitMs":
                self.assertEqual(q.wait_ms(op["now"], op["interval"]), op["expect"],
                                 (vector["id"], op))
            elif kind == "check":
                exp = op["expect"]
                if "size" in exp:
                    self.assertEqual(q.size(), exp["size"], (vector["id"], op))
                if "empty" in exp:
                    self.assertEqual(q.empty(), exp["empty"], (vector["id"], op))
                if "pressed" in exp:
                    self.assertEqual(q.pressed, exp["pressed"], (vector["id"], op))
                if "release_pending" in exp:
                    self.assertEqual(q.release_wanted, exp["release_pending"], (vector["id"], op))
                if "dropped" in exp:
                    self.assertEqual(q.dropped, exp["dropped"], (vector["id"], op))
                if "merged" in exp:
                    self.assertEqual(q.merged, exp["merged"], (vector["id"], op))
            elif kind == "clear":
                q.clear()
            else:
                raise AssertionError("unknown op " + kind)

        for op in vector["ops"]:
            run(op)

    def test_input_queue_vectors(self):
        for v in TOUCH["input_queue_vectors"]:
            with self.subTest(vector=v["id"]):
                self._run_ops(v)

    def test_input_queue_pack_vectors(self):
        for v in TOUCH["input_queue_pack_vectors"]:
            with self.subTest(vector=v["id"]):
                wire = ref_touch_rec(v["action"], v["x"], v["y"], v["z"])
                self.assertEqual(wire.hex(), v["hex"])
                # Java pack is explicit byte-by-byte little endian; verify the
                # fields land at the documented offsets.
                self.assertEqual(wire[0], v["action"] & 0xFF)
                self.assertEqual(int.from_bytes(wire[1:3], "little"), v["x"])
                self.assertEqual(int.from_bytes(wire[3:5], "little"), v["y"])
                self.assertEqual(int.from_bytes(wire[5:9], "little"), v["z"])

    def test_drain_emission_order_note_example(self):
        ex = TOUCH["phone_emission"]["order_example"]
        wire = bytes.fromhex(ex["records_hex"])
        self.assertEqual(wire, ref_touch_rec(1, 10, 20, 0) + ref_touch_rec(2, 12, 22, 0)
                         + ref_touch_rec(3, 13, 23, 0))


class ClockModelTests(unittest.TestCase):
    def test_stale_skip_vectors(self):
        c = CLOCK["constants"]
        for v in CLOCK["stale_vectors"]:
            with self.subTest(vector=v["id"]):
                self.assertEqual(v["lat_us"] > c["stale_skip_us"], v["skip"])

    def test_sample_window_vectors(self):
        c = CLOCK["constants"]
        for v in CLOCK["sample_window_vectors"]:
            with self.subTest(vector=v["id"]):
                sampled = (c["sample_lat_min_us_exclusive"] < v["lat_us"]
                           < c["sample_lat_max_us_exclusive"])
                self.assertEqual(sampled, v["sampled"])
                self.assertEqual(sampled and v["lat_us"] > 0, v["contributes_positive_min"])

    def test_early_fix_decision_vectors(self):
        for v in CLOCK["early_fix_vectors"]:
            with self.subTest(vector=v["id"]):
                frame = v["frames"]
                if (not v["clock_fixed"] and frame > 0 and frame % 10 == 0 and frame <= 120
                        and v["lat_min_all"] is not None and v["lat_min_all"] < -3000):
                    got = max(v["lat_min_all"], -2000000)
                else:
                    got = None
                self.assertEqual(got, v["expect_fix"])

    def test_report_fix_decision_vectors(self):
        for v in CLOCK["report_fix_vectors"]:
            with self.subTest(vector=v["id"]):
                got = None
                if v["lat_min_all"] is not None and v["lat_min_all"] < -3000:
                    got = max(v["lat_min_all"], -2000000)
                self.assertEqual(got, v["expect_fix"])

    def test_drift_vectors(self):
        for v in CLOCK["drift_vectors"]:
            with self.subTest(vector=v["id"]):
                got = drift_step(v["floor_us"], v["lat_min_us"])
                for key in ("action", "excess_us", "new_floor_us", "skew_delta_us"):
                    self.assertEqual(got[key], v[key], key)

    def test_pts_synthesis_vectors(self):
        for v in CLOCK["pts_vectors"]:
            with self.subTest(vector=v["id"]):
                got = (v["frame_index"] * 1000000) // max(v["fps"], 1)
                self.assertEqual(got, v["pts_us"])

    def test_percentile_vectors(self):
        for v in CLOCK["percentile_vectors"]:
            with self.subTest(vector=v["id"]):
                got = percentile_ms(v["values_us"], v["p"], v.get("shown_latency_us", -1))
                self.assertAlmostEqual(got, v["expected_ms"], places=9)

    def test_shown_latency_vectors(self):
        for v in CLOCK["shown_latency_vectors"]:
            with self.subTest(vector=v["id"]):
                got = shown_latency(v["host_stamp_us"], v["recv_us"], v["now_us"])
                self.assertEqual(got["ignored"], v["ignored"])
                if not v["ignored"]:
                    self.assertEqual(got["shown_us"], v["shown_us"])
                    self.assertEqual(got["net_us"], v["net_us"])
                    self.assertEqual(got["decode_us"], v["decode_us"])
                    self.assertEqual(got["add_to_window"], v["add_to_window"])

    def test_dxu1_line_vectors(self):
        for v in CLOCK["dxu1_vectors"]:
            with self.subTest(vector=v["id"]):
                line = dxu1_line(v["frames"], v["bytes"], v["secs_ms"],
                                 v["shown_delta"], v["decoder_latency_p50_ms"],
                                 v["lat_sum"], v["lat_count"])
                self.assertEqual(line, v["expected"])
                # Host parser must accept every line the phone can emit.
                parsed = server.StreamServer._parse_stats(line.encode("ascii"))
                self.assertIsNotNone(parsed)

    def test_report_reset_contract(self):
        vectors = {v["id"]: v for v in CLOCK["report_reset_vectors"]}
        self.assertEqual(set(vectors["report-resets-window-not-fix-state"]["reset"]),
                         {"frames", "bytes", "lat_sum", "lat_count", "lat_min", "last_report"})
        self.assertEqual(set(vectors["report-resets-window-not-fix-state"]["kept"]),
                         {"lat_min_all", "lat_floor_us", "lat_min_all_until_fix"})
        self.assertIn("lat_floor_us", vectors["fix-resets-all-window-state"]["reset"])

    def test_stream_clock_early_fix_scenario(self):
        model = StreamClockModel(skew=500000.0)
        for _ in range(9):
            model.observe(-5000)
            self.assertIsNone(model.maybe_early_fix())
        self.assertFalse(model.clock_fixed)
        self.assertEqual(model.frames, 9)
        model.observe(-5000)
        self.assertEqual(model.maybe_early_fix(), -5000)
        self.assertTrue(model.clock_fixed)
        self.assertEqual(model.skew, 495000.0)
        self.assertEqual(model.frames, 0)
        self.assertEqual(model.lat_sum, 0)
        self.assertEqual(model.lat_count, 0)
        self.assertIsNone(model.lat_min)
        self.assertIsNone(model.lat_min_all)
        self.assertIsNone(model.floor)
        # Once fixed, no further early correction is possible.
        for _ in range(20):
            model.observe(-9000)
        self.assertIsNone(model.maybe_early_fix())

    def test_stream_clock_early_fix_out_of_window_and_threshold(self):
        # Samples outside the strict (-1 s, +5 s) window never enter latMinAll,
        # so the defensive -2 s clamp cannot be reached through the normal
        # receive path; it is still specified as a decision-level vector.
        model = StreamClockModel()
        for _ in range(10):
            model.observe(-5000000)
        self.assertIsNone(model.lat_min_all)
        self.assertEqual(model.frames, 10)
        self.assertIsNone(model.maybe_early_fix())
        self.assertFalse(model.clock_fixed)

        model2 = StreamClockModel()
        for _ in range(10):
            model2.observe(-900000)
        self.assertEqual(model2.maybe_early_fix(), -900000)
        self.assertEqual(model2.skew, -900000.0)

        model3 = StreamClockModel()
        for _ in range(10):
            model3.observe(-3000)
        self.assertIsNone(model3.maybe_early_fix())
        self.assertFalse(model3.clock_fixed)
        self.assertEqual(model3.lat_min_all, -3000)

    def test_stream_clock_report_fix_then_drift(self):
        # Report fix path when early check has not fired (e.g. all negatives
        # arrived between frame checks and stayed below -3 ms).
        model = StreamClockModel(skew=1000.0)
        model.observe(-4001)  # frame 1; also below -3 ms
        self.assertIsNone(model.maybe_early_fix())
        res = model.report(2000)
        self.assertEqual(res["fixed"], -4001)
        self.assertEqual(model.skew, 1000.0 - 4001)
        self.assertTrue(model.clock_fixed)
        self.assertIsNone(model.lat_min_all)
        self.assertIsNone(model.floor)
        self.assertEqual(model.last_report, 2000)

        # Clean stream: first report sets the floor, next drift > 50 us adjusts.
        m2 = StreamClockModel()
        for _ in range(10):
            m2.observe(1000)
        r1 = m2.report(2000)
        self.assertEqual(r1["drift_action"], "set_floor")
        self.assertEqual(m2.floor, 1000)
        self.assertEqual(m2.skew, 0.0)
        self.assertEqual(m2.lat_min, None)  # report reset the window minimum
        self.assertEqual(m2.lat_min_all, 1000)  # kept until a fix

        for _ in range(10):
            m2.observe(1100)
        r2 = m2.report(4000)
        self.assertEqual(r2["drift_action"], "adjust")
        self.assertEqual(r2["excess"], 100)
        self.assertEqual(m2.skew, 100.0)
        self.assertEqual(m2.floor, 1000)

        # Exactly 50 us over the floor: no adjustment.
        m3 = StreamClockModel()
        for _ in range(10):
            m3.observe(1000)
        m3.report(2000)
        for _ in range(10):
            m3.observe(1050)
        r3 = m3.report(4000)
        self.assertEqual(r3["drift_action"], "none")
        self.assertEqual(m3.skew, 0.0)

        # 1501 us over: reset the floor instead of adding a large step.
        m4 = StreamClockModel()
        for _ in range(10):
            m4.observe(1000)
        m4.report(2000)
        for _ in range(10):
            m4.observe(2501)
        r4 = m4.report(4000)
        self.assertEqual(r4["drift_action"], "reset_floor")
        self.assertEqual(m4.floor, 2501)
        self.assertEqual(m4.skew, 0.0)


if __name__ == "__main__":
    unittest.main()
