"""Stage 3 protocol-and-session interop tests (Rust dx-app vs legacy Python oracle).

Run with::

    python -B -m unittest tests.test_rust_session_interop -v

The tests compare the Rust implementation against the legacy Python oracle
(host/server.py, host/touch.py and the reference helpers in
tests/test_protocol_vectors.py) through the dx-app ``proto`` CLI and through a
real loopback ``dx-app session run --replay ...`` session driven by a scripted
phone socket.

Binary lookup: DX_APP_EXE, then DX_APP_BIN, then
rust/target/{release,debug}/dx-app.exe.  Without a binary the module skips.
"""
import atexit
import json
import os
import re
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import time
import unittest

_ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
_HOST = os.path.join(_ROOT, "host")
for _path in (_HOST, _ROOT):
    if _path not in sys.path:
        sys.path.insert(0, _path)

# The legacy oracle: host/server.py, host/clock.py, host/touch.py and the
# reference reader models (ref_handshake_at, ref_decode_stream, ...).
from tests import test_protocol_vectors as oracle  # noqa: E402

_FIX = os.path.join(_ROOT, "tests", "fixtures", "protocol")


def _load(name):
    with open(os.path.join(_FIX, name), encoding="utf-8") as handle:
        return json.load(handle)


VIDEO = _load("video.json")
UPLINK = _load("uplink.json")
TOUCH = _load("touch.json")

_TMP_ROOT = os.path.join(_ROOT, "rust", "target", "test-tmp")


def _tempdir(prefix):
    os.makedirs(_TMP_ROOT, exist_ok=True)
    path = tempfile.mkdtemp(prefix=prefix, dir=_TMP_ROOT)
    atexit.register(shutil.rmtree, path, True)
    return path


def _find_dx_app():
    candidates = []
    for name in ("DX_APP_EXE", "DX_APP_BIN"):
        value = os.environ.get(name)
        if value:
            candidates.append(value)
    candidates.extend([
        os.path.join(_ROOT, "rust", "target", "release", "dx-app.exe"),
        os.path.join(_ROOT, "rust", "target", "debug", "dx-app.exe"),
    ])
    for candidate in candidates:
        if candidate and os.path.isfile(candidate):
            return os.path.abspath(candidate)
    return None


DX_APP = _find_dx_app()
SKIP_REASON = "dx-app binary not found; build the rust workspace or set DX_APP_EXE"


def _expected_identity():
    """Version/stage printed by the dx-app binary (or workspace fallback)."""
    if DX_APP:
        proc = subprocess.run(
            [DX_APP, "--version"], capture_output=True, text=True,
            encoding="utf-8", errors="replace", timeout=30, check=False,
        )
        match = re.fullmatch(
            r"DroidExtend (\S+) \(stage (\d+): ([^)]+)\)", proc.stdout.strip()
        )
        if proc.returncode == 0 and match:
            return match.group(1), int(match.group(2)), match.group(3)
    version_file = os.path.join(_ROOT, "rust", "Cargo.toml")
    version, stage, stage_name = "0.0.0", 0, "unknown"
    try:
        with open(version_file, encoding="utf-8") as handle:
            m = re.search(r'^version = "([^"]+)"', handle.read(), re.M)
        if m:
            version = m.group(1)
        with open(os.path.join(_ROOT, "rust", "dx-core", "src", "lib.rs"), encoding="utf-8") as handle:
            src = handle.read()
        ms = re.search(r'STAGE:\s*u32\s*=\s*(\d+)', src)
        mn = re.search(r'STAGE_NAME:\s*&str\s*=\s*"([^"]+)"', src)
        if ms and mn:
            stage, stage_name = int(ms.group(1)), mn.group(1)
    except OSError:
        pass
    return version, stage, stage_name


EXPECTED_VERSION, EXPECTED_STAGE, EXPECTED_STAGE_NAME = _expected_identity()
EXPECTED_VERSION_LINE = (
    f"DroidExtend {EXPECTED_VERSION} (stage {EXPECTED_STAGE}: {EXPECTED_STAGE_NAME})"
)

# Two H.264 access units split on AUD boundaries; ReplayCapture must emit
# exactly these two payloads (same clip as rust/dx-session tests).
_UNIT_1 = bytes.fromhex(
    "0000000109f0"
    "000000016742001e"
    "0000000168ce"
    "00000001658884"
)
_UNIT_2 = bytes.fromhex("0000000109f0" "00000001419a")
_ANNEXB_UNITS = (_UNIT_1, _UNIT_2)
REPLAY_BYTES = _UNIT_1 + _UNIT_2
NOTE_NVENC_H264 = "NVENC VBR Q20 · 40Mbps"

SUMMARY_KEYS = {
    "ok", "version", "stage", "stage_name", "port", "duration_requested_ms",
    "elapsed_ms", "state", "ever_client", "clients_total", "reconnects",
    "keyframe_requests", "frames_sent", "bytes_sent", "dropped", "slow",
    "server", "capture", "client", "link", "recoveries", "last_stats_line",
    "events", "logs", "stop", "warnings",
    "wire_bytes", "backend_used", "trace_path", "touch",
}
LOG_LINE_RE = re.compile(r"^\d{2}:\d{2}:\d{2} \[(INFO|WARN)\] .+$")


def run_app(args, timeout=30):
    proc = subprocess.run(
        [DX_APP] + list(args), stdout=subprocess.PIPE, stderr=subprocess.PIPE,
        timeout=timeout,
    )
    return (
        proc.returncode,
        proc.stdout.decode("utf-8", "replace"),
        proc.stderr.decode("utf-8", "replace"),
    )


def proto_call(*args):
    code, out, err = run_app(["proto"] + list(args))
    value = None
    if out.strip():
        try:
            value = json.loads(out)
        except ValueError:
            value = None
    return code, value, out, err


def proto_json(*args):
    code, value, _out, err = proto_call(*args)
    return code, value, err


def free_port():
    probe = socket.socket()
    probe.bind(("127.0.0.1", 0))
    port = probe.getsockname()[1]
    probe.close()
    return port


def write_replay(directory, name="clip.h264", data=REPLAY_BYTES):
    path = os.path.join(directory, name)
    with open(path, "wb") as handle:
        handle.write(data)
    return path


def logs_contain(summary, needle):
    return any(needle in line for line in summary["logs"])


def logs_count(summary, needle):
    return sum(1 for line in summary["logs"] if needle in line)


class SessionRunner:
    """Runs ``dx-app session run`` with stdout/stderr captured to temp files."""

    def __init__(self, args, timeout=30):
        self._out = tempfile.TemporaryFile()
        self._err = tempfile.TemporaryFile()
        self.proc = subprocess.Popen(
            [DX_APP, "session", "run"] + list(args),
            stdout=self._out, stderr=self._err,
        )
        self._finished = False

    def finish(self, timeout=20.0):
        try:
            code = self.proc.wait(timeout=timeout)
        except subprocess.TimeoutExpired:
            self.proc.kill()
            self.proc.wait(5)
            self.cleanup()
            raise AssertionError("dx-app session run did not exit within %.1fs" % timeout)
        self._finished = True
        self._out.seek(0)
        self._err.seek(0)
        out = self._out.read().decode("utf-8", "replace")
        err = self._err.read().decode("utf-8", "replace")
        self.cleanup()
        return code, out, err

    def cleanup(self):
        if not self._finished and self.proc.poll() is None:
            self.proc.kill()
            try:
                self.proc.wait(5)
            except Exception:
                pass
        self._finished = True
        for handle in (self._out, self._err):
            try:
                handle.close()
            except Exception:
                pass


class Phone:
    """Scripted phone socket using the wire format decoded by the oracle."""

    def __init__(self, sock, timeout=5.0):
        self.sock = sock
        self.sock.settimeout(timeout)
        self.buf = bytearray()

    @classmethod
    def connect(cls, port, proc=None, timeout=5.0):
        deadline = time.time() + timeout
        last_error = None
        while time.time() < deadline:
            if proc is not None and proc.poll() is not None:
                raise AssertionError(
                    "dx-app session exited before the port accepted connections "
                    "(code %s)" % proc.returncode
                )
            try:
                sock = socket.create_connection(("127.0.0.1", port), timeout=1.0)
            except OSError as exc:
                last_error = exc
                time.sleep(0.02)
                continue
            sock.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            return cls(sock)
        raise AssertionError("could not connect to 127.0.0.1:%d: %s" % (port, last_error))

    def send(self, data):
        self.sock.sendall(data)

    def send_line(self, text):
        self.send(text.encode("utf-8") + b"\n")

    def _fill(self, n, timeout):
        deadline = time.time() + timeout
        while len(self.buf) < n:
            remaining = deadline - time.time()
            if remaining <= 0:
                raise AssertionError(
                    "timed out waiting for %d bytes (have %d)" % (n, len(self.buf))
                )
            self.sock.settimeout(remaining)
            try:
                chunk = self.sock.recv(max(4096, n - len(self.buf)))
            except socket.timeout:
                raise AssertionError(
                    "timed out waiting for %d bytes (have %d)" % (n, len(self.buf))
                )
            if not chunk:
                raise EOFError("socket closed with %d/%d bytes" % (len(self.buf), n))
            self.buf.extend(chunk)
        out = bytes(self.buf[:n])
        del self.buf[:n]
        return out

    def read_header(self, timeout=5.0):
        fixed = self._fill(24, timeout)
        magic = fixed[:4]
        if magic not in (b"DXS3", b"DXS2"):
            raise AssertionError("bad handshake magic %r" % magic)
        width, height, fps = struct.unpack("<III", fixed[4:16])
        stamp = struct.unpack("<Q", fixed[16:24])[0]
        raw = fixed
        note = b""
        if magic == b"DXS3":
            length = self._fill(1, timeout)[0]
            note = self._fill(length, timeout) if length else b""
            raw = fixed + bytes([length]) + note
        return {
            "magic": magic.decode("ascii"),
            "width": width,
            "height": height,
            "fps": fps,
            "host_now_us": stamp,
            "note_bytes": note,
            "raw": raw,
        }

    def read_frame(self, timeout=5.0):
        head = self._fill(4, timeout)
        raw_len = struct.unpack("<I", head)[0]
        length = oracle.s32(raw_len)
        if length <= 0 or length > oracle.server.MAX_UNIT:
            raise AssertionError("bad frame length %d" % length)
        stamp = struct.unpack("<Q", self._fill(8, timeout))[0]
        payload = self._fill(length, timeout)
        return {"len": length, "stamp_us": stamp, "payload": payload}

    def expect_closed(self, timeout=3.0):
        deadline = time.time() + timeout
        self.sock.settimeout(0.2)
        while time.time() < deadline:
            try:
                chunk = self.sock.recv(4096)
            except socket.timeout:
                continue
            except OSError:
                return True
            if not chunk:
                return True
            self.buf.extend(chunk)
        return False

    def close(self):
        try:
            self.sock.close()
        except OSError:
            pass


TOUCH_KEYS = {
    "enabled", "active", "port", "auth", "active_client", "events", "clients",
    "notices", "received", "merged", "double_clicks", "rejected_auth",
    "legacy_clients", "authenticated_clients",
}


def assert_summary_shape(testcase, summary):
    testcase.assertEqual(set(summary.keys()), SUMMARY_KEYS)
    testcase.assertEqual(set(summary["touch"].keys()), TOUCH_KEYS)
    testcase.assertEqual(summary["touch"]["enabled"], False)
    testcase.assertEqual(summary["touch"]["active"], False)
    testcase.assertEqual(summary["touch"]["port"], 0)
    testcase.assertEqual(summary["touch"]["auth"], "compat")
    testcase.assertEqual(
        set(summary["server"].keys()),
        {"sent", "dropped", "bytes", "clients", "slow", "send_ms"},
    )
    testcase.assertEqual(
        set(summary["capture"].keys()),
        {"active", "backend", "width", "height", "fps", "frames", "bytes",
         "capture_fps", "capture_mbps"},
    )
    testcase.assertEqual(
        set(summary["client"].keys()),
        {"connected", "hz", "portrait", "keyframe_requests", "last_stats",
         "stats_age_ms"},
    )
    testcase.assertEqual(
        set(summary["link"].keys()),
        {"enabled", "serial", "link_back", "repairs", "attempts"},
    )
    testcase.assertEqual(
        set(summary["stop"].keys()),
        {"already_stopped", "elapsed_ms", "server_stop_ms", "capture_stop_ms", "state"},
    )
    for event in summary["events"]:
        testcase.assertEqual(set(event.keys()), {"seq", "at_ms", "kind", "detail"})
    seqs = [event["seq"] for event in summary["events"]]
    testcase.assertEqual(seqs, list(range(1, len(seqs) + 1)))
    testcase.assertEqual(summary["version"], EXPECTED_VERSION)
    testcase.assertEqual(summary["stage"], EXPECTED_STAGE)
    testcase.assertEqual(summary["stage_name"], EXPECTED_STAGE_NAME)


def event_kinds(summary):
    return [event["kind"] for event in summary["events"]]


@unittest.skipUnless(DX_APP, SKIP_REASON)
class ProtoCliOracleTests(unittest.TestCase):
    """dx-app proto CLI compared against the legacy Python oracle."""

    def test_version_matches_stage3_contract(self):
        code, out, err = run_app(["--version"])
        self.assertEqual(code, 0)
        self.assertEqual(out.strip(), EXPECTED_VERSION_LINE)
        self.assertEqual(err, "")

    def test_proto_help_and_usage_errors_exit_two(self):
        code, out, err = run_app(["proto", "--help"])
        self.assertEqual((code, err), (0, ""))
        self.assertIn("USAGE:", out)
        self.assertIn("parse-header", out)
        code2, out2, err2 = run_app(["proto", "help"])
        self.assertEqual((code2, out2, err2), (0, out, ""))

        code, out, err = run_app(["proto"])
        self.assertEqual(code, 2)
        self.assertEqual(out, "")
        self.assertIn("missing subcommand", err)

        code, out, err = run_app(["proto", "bogus"])
        self.assertEqual(code, 2)
        self.assertEqual(out, "")
        self.assertIn("unknown subcommand", err)

        code, out, err = run_app(["proto", "header", "--width", "1920"])
        self.assertEqual(code, 2)
        self.assertEqual(out, "")
        self.assertIn("missing option --height", err)

        code, out, err = run_app(["proto", "frame-header", "--len", "abc", "--stamp", "0"])
        self.assertEqual(code, 2)
        self.assertEqual(out, "")
        self.assertIn("invalid value for --len", err)

        code, out, err = run_app(["proto", "header", "--width", "1920",
                                  "--height", "1080", "--fps", "60", "--bogus", "1"])
        self.assertEqual(code, 2)
        self.assertEqual(out, "")
        self.assertIn("unknown option '--bogus'", err)

        code, out, err = run_app(["proto", "--json", "bogus"])
        self.assertEqual(code, 2)
        self.assertEqual(err, "")
        value = json.loads(out)
        self.assertEqual(value["ok"], False)
        self.assertIn("unknown subcommand", value["error"])

    def test_proto_header_vectors_match_oracle(self):
        for row in VIDEO["header_vectors"]:
            with self.subTest(vector=row["id"]):
                args = [
                    "header",
                    "--width", str(row["width"]),
                    "--height", str(row["height"]),
                    "--fps", str(row["fps"]),
                    "--stamp", str(row["host_now_us"]),
                ]
                if row["note"]:
                    args += ["--note", row["note"]]
                code, value, err = proto_json(*args)
                self.assertEqual(code, 0, err)
                self.assertEqual(
                    value,
                    {
                        "ok": True,
                        "magic": "DXS3",
                        "hex": row["header_hex"],
                        "len": row["header_len"],
                    },
                    row["id"],
                )
                expected = oracle.ref_header_dxs3(
                    row["width"], row["height"], row["fps"],
                    row["host_now_us"], row["note"],
                )
                self.assertEqual(value["hex"], expected.hex(), row["id"])
                self.assertEqual(len(expected), row["header_len"], row["id"])

                pcode, parsed, perr = proto_json("parse-header", "--hex", value["hex"])
                self.assertEqual(pcode, 0, perr)
                phone = row["phone"]
                self.assertEqual(
                    parsed,
                    {
                        "ok": True,
                        "magic": "DXS3",
                        "width": row["width"],
                        "height": row["height"],
                        "fps": row["fps"],
                        "host_now_us": row["host_now_us"],
                        "note": phone["note"],
                        "codec": phone["codec"],
                        "consumed": row["header_len"],
                    },
                    row["id"],
                )
                hs, consumed = oracle.ref_handshake_at(bytes.fromhex(value["hex"]), 0)
                self.assertEqual(consumed, row["header_len"], row["id"])
                self.assertEqual(hs["note"], phone["note"], row["id"])
                self.assertEqual(hs["codec"], phone["codec"], row["id"])
                self.assertEqual(hs["host_now_us"], row["host_now_us"], row["id"])

    def test_proto_dxs2_vectors_match_oracle(self):
        for row in VIDEO["dxs2_vectors"]:
            with self.subTest(vector=row["id"]):
                code, value, err = proto_json(
                    "header",
                    "--width", str(row["width"]),
                    "--height", str(row["height"]),
                    "--fps", str(row["fps"]),
                    "--stamp", str(row["host_now_us"]),
                    "--dxs2",
                )
                self.assertEqual(code, 0, err)
                expected = (
                    b"DXS2" + struct.pack(
                        "<IIIQ", row["width"], row["height"], row["fps"], row["host_now_us"]
                    )
                )
                self.assertEqual(
                    value,
                    {
                        "ok": True,
                        "magic": "DXS2",
                        "hex": row["wire_hex"],
                        "len": row["wire_len"],
                    },
                    row["id"],
                )
                self.assertEqual(value["hex"], expected.hex(), row["id"])
                self.assertEqual(len(expected), 24, row["id"])

                pcode, parsed, perr = proto_json("parse-header", "--hex", row["wire_hex"])
                self.assertEqual(pcode, 0, perr)
                self.assertEqual(
                    parsed,
                    {
                        "ok": True,
                        "magic": "DXS2",
                        "width": row["width"],
                        "height": row["height"],
                        "fps": row["fps"],
                        "host_now_us": row["host_now_us"],
                        "note": "",
                        "codec": "h264",
                        "consumed": 24,
                    },
                    row["id"],
                )

    def test_proto_parse_header_bad_wire_matches_oracle(self):
        for row in VIDEO["bad_stream_vectors"]:
            with self.subTest(vector=row["id"]):
                wire = bytes.fromhex(row["wire_hex"])
                try:
                    _hs, pos = oracle.ref_handshake_at(wire, 0)
                    oracle_error = None
                except oracle.PhoneError as exc:
                    oracle_error = exc.error
                    pos = None
                code, value, err = proto_json("parse-header", "--hex", row["wire_hex"])
                if oracle_error is None and row["id"] == "dxs3-no-note-length":
                    # The frame-level oracle reader accepts the 24-byte fixed
                    # prefix and fails later with eof on the frame length; the
                    # header parser needs the DXS3 note-length byte and reports
                    # eof immediately (contract §1).
                    self.assertEqual(code, 1, row["id"])
                    self.assertEqual(err, "", row["id"])
                    self.assertEqual(value, {"ok": False, "error": "eof"}, row["id"])
                elif oracle_error is None:
                    self.assertEqual(code, 0, row["id"])
                    self.assertTrue(value["ok"], row["id"])
                    self.assertEqual(value["consumed"], pos, row["id"])
                else:
                    self.assertEqual(code, 1, row["id"])
                    self.assertEqual(err, "", row["id"])
                    self.assertEqual(
                        value,
                        {"ok": False, "error": oracle_error},
                        row["id"],
                    )

    def test_proto_frame_header_vectors_match_oracle(self):
        for row in VIDEO["frame_header_vectors"]:
            with self.subTest(vector=row["id"]):
                wire = bytes.fromhex(row["header_hex"])
                length = oracle.s32(struct.unpack_from("<I", wire, 0)[0])
                stamp = struct.unpack_from("<Q", wire, 4)[0]
                phone = row["phone"]
                if phone["accepted"]:
                    code, value, err = proto_json(
                        "frame-header", "--len", str(length), "--stamp", str(stamp)
                    )
                    self.assertEqual(code, 0, err)
                    self.assertEqual(value["ok"], True)
                    self.assertEqual(value["hex"], row["header_hex"])
                    self.assertEqual(
                        value["hex"],
                        oracle.ref_frame_header(length, stamp).hex(),
                    )
                    self.assertEqual(value["len"], length)
                    self.assertEqual(value["stamp_us"], stamp)
                    pcode, parsed, perr = proto_json(
                        "parse-frame-header", "--hex", row["header_hex"]
                    )
                    self.assertEqual(pcode, 0, perr)
                    self.assertEqual(
                        parsed, {"ok": True, "len": length, "stamp_us": stamp}
                    )
                else:
                    pcode, parsed, perr = proto_json(
                        "parse-frame-header", "--hex", row["header_hex"]
                    )
                    self.assertEqual(pcode, 1, row["id"])
                    self.assertEqual(perr, "")
                    self.assertEqual(
                        parsed, {"ok": False, "error": phone["error"]}, row["id"]
                    )
                    code, value, err = proto_json(
                        "frame-header", "--len", str(phone["length_signed"]),
                        "--stamp", "0",
                    )
                    self.assertEqual(code, 1, row["id"])
                    self.assertEqual(err, "")
                    self.assertEqual(
                        value, {"ok": False, "error": phone["error"]}, row["id"]
                    )

    def test_proto_encode_frame_and_decode_stream_match_oracle(self):
        for row in VIDEO["stream_vectors"]:
            with self.subTest(vector=row["id"]):
                wire = bytes.fromhex(row["wire_hex"])
                oracle_phone = oracle.ref_decode_stream(wire)
                _hs, header_len = oracle.ref_handshake_at(wire, 0)
                code, value, err = proto_json("decode-stream", "--hex", row["wire_hex"])
                self.assertEqual(code, 0, err)
                expected_frames = [
                    {
                        "len": frame["length"],
                        "stamp_us": frame["stamp_us"],
                        "payload_hex": frame["payload_hex"],
                    }
                    for frame in oracle_phone["frames"]
                ]
                self.assertEqual(
                    value,
                    {"ok": True, "frames": expected_frames, "count": len(expected_frames)},
                    row["id"],
                )
                pieces = []
                for frame in oracle_phone["frames"]:
                    ecode, encoded, eerr = proto_json(
                        "encode-frame",
                        "--payload-hex", frame["payload_hex"],
                        "--stamp", str(frame["stamp_us"]),
                    )
                    self.assertEqual(ecode, 0, eerr)
                    piece = oracle.ref_frame_header(frame["length"], frame["stamp_us"]) \
                        + bytes.fromhex(frame["payload_hex"])
                    self.assertEqual(encoded, {"ok": True, "hex": piece.hex()})
                    pieces.append(piece)
                self.assertEqual(b"".join(pieces), wire[header_len:], row["id"])

    def test_proto_bad_stream_vectors_match_oracle(self):
        for row in VIDEO["bad_stream_vectors"]:
            with self.subTest(vector=row["id"]):
                wire = bytes.fromhex(row["wire_hex"])
                with self.assertRaises(oracle.PhoneError) as ctx:
                    oracle.ref_decode_stream(wire)
                self.assertEqual(ctx.exception.error, row["error"], row["id"])
                code, value, err = proto_json("decode-stream", "--hex", row["wire_hex"])
                self.assertEqual(code, 1, row["id"])
                self.assertEqual(err, "", row["id"])
                self.assertEqual(
                    value, {"ok": False, "error": row["error"]}, row["id"]
                )

    def test_proto_stats_vectors_match_legacy_parser(self):
        for row in UPLINK["stats_vectors"]:
            with self.subTest(vector=row["id"]):
                line = row["line"]
                oracle_stats = None
                oracle_overflow = False
                try:
                    oracle_stats = oracle.server.StreamServer._parse_stats(
                        line.encode("utf-8")
                    )
                except OverflowError:
                    oracle_overflow = True
                    self.assertEqual(row["exception"], "OverflowError", row["id"])
                code, value, err = proto_json("stats", "--line", line)
                self.assertEqual(code, 0, row["id"])
                self.assertEqual(err, "", row["id"])
                self.assertTrue(value["ok"], row["id"])
                if row["id"] == "direct-parse-wrong-prefix":
                    # Documented divergence: the legacy static helper slices the
                    # first four bytes without checking the magic (the wire
                    # handler checks DXU1 before calling it); Rust
                    # parse_stats_line validates the prefix and returns None.
                    self.assertEqual(
                        oracle_stats,
                        {"recv_fps": 1, "shown_fps": 2, "kbps": 3, "latency_ms": 4},
                    )
                    self.assertIsNone(value["stats"], row["id"])
                    continue
                if oracle_overflow:
                    self.assertIsNone(value["stats"], row["id"])
                else:
                    self.assertEqual(value["stats"], oracle_stats, row["id"])
                    self.assertEqual(value["stats"], row["expected"], row["id"])

    def test_proto_hello_vectors_match_legacy_parser(self):
        for row in UPLINK["hello_vectors"]:
            with self.subTest(vector=row["id"]):
                raw = bytes.fromhex(row["raw_hex"])
                oracle_hz = oracle.server.StreamServer._parse_hello(raw)
                self.assertEqual(oracle_hz, row["expected_hz"], row["id"])
                line = row["line"].rstrip("\n")
                code, value, err = proto_json("hello", "--line", line)
                self.assertEqual(code, 0, row["id"])
                self.assertEqual(err, "", row["id"])
                self.assertEqual(
                    value,
                    {"ok": True, "hz": oracle_hz if oracle_hz else None},
                    row["id"],
                )
        for row in UPLINK["hello_overflow_vectors"]:
            with self.subTest(vector=row["id"]):
                raw = bytes.fromhex(row["raw_hex"])
                with self.assertRaises(OverflowError):
                    oracle.server.StreamServer._parse_hello(raw)
                line = row["line"].rstrip("\n")
                code, value, err = proto_json("hello", "--line", line)
                self.assertEqual(code, 0, row["id"])
                self.assertEqual(err, "", row["id"])
                # Rust ignores the line instead of letting the reader thread die.
                self.assertEqual(
                    value, {"ok": True, "hz": None, "overflow": True}, row["id"]
                )

    def test_proto_touch_and_scroll_vectors_match_oracle(self):
        for row in TOUCH["record_vectors"]:
            with self.subTest(vector=row["id"]):
                code, value, err = proto_json(
                    "touch",
                    "--action", str(row["action"]),
                    "--x", str(row["x"]),
                    "--y", str(row["y"]),
                    "--z", str(row["z"]),
                )
                self.assertEqual(code, 0, err)
                self.assertEqual(value, {"ok": True, "hex": row["hex"]})
                self.assertEqual(
                    value["hex"],
                    oracle.ref_touch_rec(
                        row["action"], row["x"], row["y"], row["z"]
                    ).hex(),
                )
                self.assertEqual(len(bytes.fromhex(value["hex"])), row["record_size"])
                pcode, parsed, perr = proto_json("parse-touch", "--hex", row["hex"])
                self.assertEqual(pcode, 0, perr)
                self.assertEqual(
                    parsed,
                    {
                        "ok": True,
                        "action": row["action"],
                        "x": row["x"],
                        "y": row["y"],
                        "z": row["z"],
                    },
                    row["id"],
                )
        for row in TOUCH["scroll_vectors"]:
            with self.subTest(vector="scroll-" + row["id"]):
                dx, dy = struct.unpack("<hh", struct.pack("<I", row["z"]))
                self.assertEqual({"dx": dx, "dy": dy}, row["host_decode"])
                code, value, err = proto_json("decode-scroll", "--z", str(row["z"]))
                self.assertEqual(code, 0, err)
                self.assertEqual(value, {"ok": True, "dx": dx, "dy": dy}, row["id"])
                tcode, touch_value, terr = proto_json(
                    "touch",
                    "--action", "4",
                    "--x", str(row["x"]),
                    "--y", str(row["y"]),
                    "--z", str(row["z"]),
                )
                self.assertEqual(tcode, 0, terr)
                self.assertEqual(touch_value, {"ok": True, "hex": row["hex"]}, row["id"])
                pcode, parsed, perr = proto_json("parse-touch", "--hex", row["hex"])
                self.assertEqual(pcode, 0, perr)
                self.assertEqual(
                    parsed,
                    {
                        "ok": True,
                        "action": 4,
                        "x": row["x"],
                        "y": row["y"],
                        "z": row["z"],
                    },
                    row["id"],
                )

    def test_proto_codec_vectors_through_parse_header(self):
        for row in VIDEO["codec_vectors"]:
            with self.subTest(vector=row["id"]):
                args = ["header", "--width", "640", "--height", "480", "--fps", "60"]
                if row["note"]:
                    args += ["--note", row["note"]]
                code, value, err = proto_json(*args)
                self.assertEqual(code, 0, err)
                pcode, parsed, perr = proto_json("parse-header", "--hex", value["hex"])
                self.assertEqual(pcode, 0, perr)
                self.assertEqual(parsed["codec"], row["codec"], row["id"])
                self.assertEqual(parsed["codec"], oracle.ref_codec(row["note"]), row["id"])

    def test_proto_runtime_errors_exit_one(self):
        cases = [
            (("parse-touch", "--hex", "00"),
             "touch record must be 9 bytes, got 1"),
            (("parse-touch", "--hex", "00" * 8),
             "touch record must be 9 bytes, got 8"),
            (("parse-touch", "--hex", "00" * 10),
             "touch record must be 9 bytes, got 10"),
            (("touch", "--action", "256", "--x", "0", "--y", "0", "--z", "0"),
             "invalid touch action 256: expected 0..=255"),
            (("touch", "--action", "1", "--x", "65536", "--y", "0", "--z", "0"),
             "invalid touch coordinate (65536, 0): expected 0..=65535"),
            (("touch", "--action", "1", "--x", "0", "--y", "0", "--z", "4294967296"),
             "invalid touch z 4294967296: expected 0..=4294967295"),
            (("decode-scroll", "--z", "-1"),
             "invalid scroll value -1: expected 0..=4294967295"),
            (("decode-scroll", "--z", "4294967296"),
             "invalid scroll value 4294967296: expected 0..=4294967295"),
            (("frame-header", "--len", "-3", "--stamp", "0"),
             "bad frame length -3"),
            (("frame-header", "--len", "8388609", "--stamp", "0"),
             "bad frame length 8388609"),
            (("parse-frame-header", "--hex", "00"), "eof"),
            (("parse-header", "--hex", "00"), "eof"),
            (("parse-header", "--hex", ""), "eof"),
            (("decode-stream", "--hex", ""), "eof"),
            (("encode-frame", "--payload-hex", "", "--stamp", "0"),
             "bad frame length 0"),
            (("parse-header", "--hex", "zz"),
             "invalid hex string: unexpected character 'z'"),
            (("parse-header", "--hex", "0"),
             "invalid hex string: odd number of digits (1)"),
        ]
        for args, expected in cases:
            with self.subTest(args=args):
                code, value, _out, err = proto_call(*args)
                self.assertEqual(code, 1, args)
                self.assertEqual(err, "", args)
                self.assertEqual(value, {"ok": False, "error": expected}, args)


@unittest.skipUnless(DX_APP, SKIP_REASON)
class SessionCliLoopbackTests(unittest.TestCase):
    """dx-app session run --replay driven over a real loopback socket."""

    def test_session_cli_help_and_usage_errors(self):
        code, out, err = run_app(["session", "--help"])
        self.assertEqual((code, err), (0, ""))
        self.assertIn("dx-app session run --replay FILE", out)
        self.assertIn("--duration", out)
        code, out, err = run_app(["session", "help"])
        self.assertEqual(code, 0)
        self.assertIn("USAGE:", out)

        code, out, err = run_app(["session", "run"])
        self.assertEqual(code, 2)
        self.assertEqual(out, "")
        self.assertIn("--replay", err)
        self.assertIn("missing required option", err)

        replay = os.path.join(_tempdir("dx-s3-usage-"), "clip.h264")
        with open(replay, "wb") as handle:
            handle.write(REPLAY_BYTES)
        code, out, err = run_app(["session", "run", "--replay", replay, "--duration", "0"])
        self.assertEqual(code, 2)
        self.assertEqual(out, "")
        self.assertIn("--duration", err)
        code, out, err = run_app(["session", "run", "--replay", replay, "--bogus"])
        self.assertEqual(code, 2)
        self.assertIn("unknown option '--bogus'", err)
        code, out, err = run_app(["session", "bogus"])
        self.assertEqual(code, 2)
        self.assertIn("unknown subcommand 'bogus'", err)

        code, out, err = run_app(["session", "--json", "run"])
        self.assertEqual(code, 2)
        self.assertEqual(err, "")
        value = json.loads(out)
        self.assertEqual(value["ok"], False)
        self.assertIn("--replay", value["error"])

        missing = os.path.join(_tempdir("dx-s3-missing-"), "does-not-exist.h264")
        code, out, err = run_app(
            ["session", "run", "--replay", missing, "--duration", "0.2",
             "--port", "0", "--json"]
        )
        self.assertEqual(code, 1)
        self.assertEqual(err, "")
        value = json.loads(out)
        self.assertEqual(value["ok"], False)
        self.assertIn("cannot load replay file", value["error"])
        self.assertIn("does-not-exist.h264", value["error"])

    def test_session_cli_replay_without_phone_summary_and_log_file(self):
        tmp = _tempdir("dx-s3-nophone-")
        replay = write_replay(tmp)
        log_path = os.path.join(tmp, "run.log")
        code, out, err = run_app(
            ["session", "run",
             "--replay", replay,
             "--port", "0",
             "--duration", "0.5",
             "--fps", "30",
             "--width", "640",
             "--height", "480",
             "--log", log_path,
             "--json"],
            timeout=20,
        )
        self.assertEqual(code, 0, err)
        summary = json.loads(out)
        assert_summary_shape(self, summary)
        self.assertTrue(summary["ok"])
        self.assertGreater(summary["port"], 0)
        self.assertEqual(summary["duration_requested_ms"], 500)
        self.assertGreaterEqual(summary["elapsed_ms"], 400)
        self.assertEqual(summary["state"], "stopped")
        self.assertFalse(summary["ever_client"])
        self.assertEqual(summary["clients_total"], 0)
        self.assertEqual(summary["reconnects"], 0)
        self.assertEqual(summary["keyframe_requests"], 0)
        self.assertEqual(summary["frames_sent"], 0)
        self.assertEqual(summary["bytes_sent"], 0)
        self.assertEqual(summary["dropped"], 0)
        self.assertEqual(summary["slow"], 0)
        self.assertEqual(
            summary["server"],
            {"sent": 0, "dropped": 0, "bytes": 0, "clients": 0, "slow": 0,
             "send_ms": 0.0},
        )
        capture = summary["capture"]
        self.assertFalse(capture["active"])
        self.assertEqual(capture["backend"], "replay")
        self.assertEqual((capture["width"], capture["height"], capture["fps"]),
                         (640, 480, 30))
        self.assertGreater(capture["frames"], 5)
        self.assertGreater(capture["bytes"], 0)
        self.assertIsInstance(capture["capture_fps"], float)
        self.assertIsInstance(capture["capture_mbps"], float)
        self.assertEqual(
            summary["client"],
            {"connected": False, "hz": 0, "portrait": None,
             "keyframe_requests": 0, "last_stats": None, "stats_age_ms": None},
        )
        self.assertEqual(
            summary["link"],
            {"enabled": False, "serial": None, "link_back": False,
             "repairs": 0, "attempts": 0},
        )
        self.assertEqual(summary["recoveries"], 0)
        self.assertIsNone(summary["last_stats_line"])
        self.assertEqual(summary["warnings"], [])
        stop = summary["stop"]
        self.assertFalse(stop["already_stopped"])
        self.assertEqual(stop["state"], "stopped")
        self.assertLess(stop["elapsed_ms"], 2000)
        self.assertLess(stop["server_stop_ms"], 2000)
        self.assertLess(stop["capture_stop_ms"], 2000)

        kinds = event_kinds(summary)
        self.assertEqual(kinds[0], "state_changed")
        self.assertEqual(summary["events"][0]["detail"], "idle->starting")
        self.assertEqual(summary["events"][1]["detail"], "starting->listening")
        self.assertIn("capture_started", kinds)
        started = [e for e in summary["events"] if e["kind"] == "capture_started"]
        self.assertEqual(started[0]["detail"], "replay 640x480@30")
        self.assertEqual(summary["events"][-4]["kind"], "state_changed")
        self.assertTrue(summary["events"][-4]["detail"].endswith("->stopping"))
        self.assertEqual(summary["events"][-3]["kind"], "stopping")
        self.assertEqual(summary["events"][-2]["kind"], "state_changed")
        self.assertEqual(summary["events"][-2]["detail"], "stopping->stopped")
        self.assertEqual(summary["events"][-1]["kind"], "stopped")

        self.assertTrue(logs_contain(summary, "监听 127.0.0.1:"))
        self.assertTrue(logs_contain(summary, "等待手机连接…"))
        self.assertTrue(logs_contain(summary, "编码器 h264_nvenc / 采集 replay"))
        self.assertTrue(logs_contain(summary, "会话已停止"))

        stderr_lines = [line for line in err.splitlines() if line.strip()]
        self.assertGreater(len(stderr_lines), 0)
        for line in stderr_lines:
            self.assertRegex(line, LOG_LINE_RE)
        with open(log_path, encoding="utf-8") as handle:
            file_lines = [line.rstrip("\n") for line in handle if line.strip()]
        self.assertEqual(file_lines, stderr_lines)
        self.assertEqual(summary["logs"], stderr_lines)

    def test_session_cli_quiet_and_no_log_suppress_stderr_and_file(self):
        tmp = _tempdir("dx-s3-quiet-")
        replay = write_replay(tmp)
        quiet_log = os.path.join(tmp, "quiet.log")
        code, out, err = run_app(
            ["session", "run", "--replay", replay, "--port", "0", "--duration", "0.3",
             "--json", "--quiet", "--log", quiet_log],
            timeout=20,
        )
        self.assertEqual(code, 0, err)
        self.assertEqual(err, "")
        summary = json.loads(out)
        assert_summary_shape(self, summary)
        self.assertTrue(summary["ok"])
        self.assertGreater(len(summary["logs"]), 0)
        self.assertTrue(all(LOG_LINE_RE.match(line) for line in summary["logs"]))
        with open(quiet_log, encoding="utf-8") as handle:
            file_lines = [line.rstrip("\n") for line in handle if line.strip()]
        self.assertEqual(file_lines, summary["logs"])

        no_log_path = os.path.join(tmp, "nolog.log")
        code, out, err = run_app(
            ["session", "run", "--replay", replay, "--port", "0", "--duration", "0.3",
             "--json", "--no-log", "--log", no_log_path],
            timeout=20,
        )
        self.assertEqual(code, 0, err)
        self.assertEqual(err, "")
        summary2 = json.loads(out)
        self.assertTrue(summary2["ok"])
        self.assertGreater(len(summary2["logs"]), 0)
        self.assertFalse(os.path.exists(no_log_path))

    def test_session_cli_loopback_handshake_frames_uplink_summary(self):
        tmp = _tempdir("dx-s3-loop-")
        replay = write_replay(tmp)
        port = free_port()
        runner = SessionRunner([
            "--replay", replay,
            "--port", str(port),
            "--duration", "2.0",
            "--fps", "60",
            "--width", "640",
            "--height", "480",
            "--json",
            "--quiet",
        ])
        phone = None
        try:
            phone = Phone.connect(port, runner.proc)
            phone.send_line("DXH1 30")
            header = phone.read_header(timeout=4.0)
            self.assertEqual(header["magic"], "DXS3")
            self.assertEqual((header["width"], header["height"], header["fps"]),
                             (640, 480, 30))
            self.assertGreater(header["host_now_us"], 0)
            self.assertEqual(header["note_bytes"].decode("utf-8"), NOTE_NVENC_H264)
            self.assertEqual(
                header["raw"],
                oracle.ref_header_dxs3(
                    640, 480, 30, header["host_now_us"], NOTE_NVENC_H264
                ),
            )
            hs, consumed = oracle.ref_handshake_at(header["raw"], 0)
            self.assertEqual(consumed, len(header["raw"]))
            self.assertEqual(hs["codec"], "h264")

            phone.send(b"DXU1 30 29 1000 12\nDXP1 1\nDXL1 hello from phone\nDXK1\n")
            payloads = []
            last_stamp = 0
            for _ in range(6):
                frame = phone.read_frame(timeout=4.0)
                self.assertIn(frame["payload"], _ANNEXB_UNITS)
                self.assertGreater(frame["stamp_us"], 0)
                self.assertGreaterEqual(frame["stamp_us"], last_stamp)
                last_stamp = frame["stamp_us"]
                payloads.append(frame["payload"])
            self.assertIn(_UNIT_1, payloads)
            self.assertIn(_UNIT_2, payloads)

            code, out, err = runner.finish(timeout=15.0)
            self.assertEqual(err, "")
            self.assertEqual(code, 0, out)
            summary = json.loads(out)
            assert_summary_shape(self, summary)
            self.assertTrue(summary["ok"])
            self.assertEqual(summary["port"], port)
            self.assertEqual(summary["duration_requested_ms"], 2000)
            self.assertEqual(summary["state"], "stopped")
            self.assertTrue(summary["ever_client"])
            self.assertEqual(summary["clients_total"], 1)
            self.assertEqual(summary["reconnects"], 0)
            self.assertEqual(summary["keyframe_requests"], 0)
            self.assertGreaterEqual(summary["frames_sent"], 6)
            self.assertEqual(summary["server"]["sent"], summary["frames_sent"])
            self.assertEqual(summary["bytes_sent"], summary["server"]["bytes"])
            self.assertEqual(summary["server"]["clients"], 1)
            self.assertEqual(summary["dropped"], 0)
            self.assertEqual(summary["slow"], 0)
            self.assertEqual(summary["warnings"], [])
            self.assertEqual(summary["capture"]["backend"], "replay")
            self.assertEqual(summary["capture"]["fps"], 30)
            self.assertGreater(summary["capture"]["frames"], 0)
            client = summary["client"]
            self.assertFalse(client["connected"])
            self.assertEqual(client["hz"], 30)
            self.assertIs(client["portrait"], True)
            self.assertEqual(client["keyframe_requests"], 1)
            self.assertEqual(
                client["last_stats"],
                {"recv_fps": 30, "shown_fps": 29, "kbps": 1000, "latency_ms": 12},
            )
            self.assertIsInstance(client["stats_age_ms"], int)
            self.assertIsNone(summary["last_stats_line"])
            self.assertEqual(summary["stop"]["state"], "stopped")
            self.assertFalse(summary["stop"]["already_stopped"])

            kinds = event_kinds(summary)
            self.assertIn("capture_started", kinds)
            self.assertIn("client_connected", kinds)
            self.assertIn("orientation_hint", kinds)
            connected = [e for e in summary["events"] if e["kind"] == "client_connected"]
            self.assertEqual(len(connected), 1)
            self.assertTrue(connected[0]["detail"].endswith(" hz=30"))
            self.assertTrue(connected[0]["detail"].startswith("127.0.0.1:"))

            self.assertTrue(logs_contain(summary, "编码器 h264_nvenc / 采集 replay"))
            self.assertTrue(logs_contain(summary, "手机已连接: 127.0.0.1:"))
            self.assertTrue(logs_contain(summary, "手机面板刷新率 30Hz"))
            self.assertTrue(logs_contain(summary, "手机方向: 竖屏"))
            self.assertTrue(logs_contain(summary, "手机: hello from phone"))
            self.assertTrue(logs_contain(
                summary, "编码帧率 60 → 30 fps（对齐手机面板 30Hz）"
            ))
            self.assertTrue(logs_contain(
                summary,
                "手机现在是竖屏，虚拟屏是横屏；点「停止」再「开始投屏」就按手机的方向重排",
            ))
            self.assertFalse(logs_contain(summary, "手机请求关键帧"))
            self.assertFalse(logs_contain(summary, "采集中断"))
        finally:
            if phone is not None:
                phone.close()
            runner.cleanup()

    def test_session_cli_loopback_late_hello_arrives_after_header(self):
        tmp = _tempdir("dx-s3-late-")
        replay = write_replay(tmp)
        port = free_port()
        runner = SessionRunner([
            "--replay", replay,
            "--port", str(port),
            "--duration", "3.2",
            "--fps", "60",
            "--width", "640",
            "--height", "480",
            "--no-match-phone",
            "--json",
            "--quiet",
        ])
        phone = None
        try:
            phone = Phone.connect(port, runner.proc)
            started = time.time()
            header = phone.read_header(timeout=4.5)
            waited = time.time() - started
            self.assertGreaterEqual(waited, 1.3)
            self.assertLess(waited, 3.5)
            self.assertEqual(header["magic"], "DXS3")
            self.assertEqual((header["width"], header["height"], header["fps"]),
                             (640, 480, 60))
            self.assertGreater(header["host_now_us"], 0)
            self.assertEqual(header["note_bytes"].decode("utf-8"), NOTE_NVENC_H264)

            phone.send_line("DXH1 45")
            frame = phone.read_frame(timeout=4.0)
            self.assertIn(frame["payload"], _ANNEXB_UNITS)

            code, out, err = runner.finish(timeout=15.0)
            self.assertEqual(err, "")
            self.assertEqual(code, 0, out)
            summary = json.loads(out)
            assert_summary_shape(self, summary)
            self.assertTrue(summary["ok"])
            self.assertEqual(summary["clients_total"], 1)
            self.assertEqual(summary["client"]["hz"], 45)
            self.assertEqual(summary["capture"]["fps"], 45)
            connected = [e for e in summary["events"] if e["kind"] == "client_connected"]
            self.assertEqual(len(connected), 1)
            self.assertTrue(connected[0]["detail"].endswith(" hz=0"))
            self.assertTrue(logs_contain(summary, "手机面板刷新率 45Hz（握手之后才到）"))
            self.assertTrue(logs_contain(
                summary, "编码帧率 60 → 45 fps（对齐手机面板 45Hz）"
            ))
        finally:
            if phone is not None:
                phone.close()
            runner.cleanup()

    def test_session_cli_live_replacement_second_phone(self):
        tmp = _tempdir("dx-s3-replace-")
        replay = write_replay(tmp)
        port = free_port()
        runner = SessionRunner([
            "--replay", replay,
            "--port", str(port),
            "--duration", "2.4",
            "--fps", "60",
            "--width", "640",
            "--height", "480",
            "--no-match-phone",
            "--json",
            "--quiet",
        ])
        phone1 = None
        phone2 = None
        try:
            phone1 = Phone.connect(port, runner.proc)
            phone1.send_line("DXH1 60")
            header1 = phone1.read_header(timeout=4.0)
            self.assertEqual(header1["fps"], 60)
            self.assertIn(phone1.read_frame(timeout=4.0)["payload"], _ANNEXB_UNITS)

            phone2 = Phone.connect(port, runner.proc)
            phone2.send_line("DXH1 30")
            header2 = phone2.read_header(timeout=4.0)
            self.assertEqual(header2["fps"], 30)
            self.assertTrue(phone1.expect_closed(3.0),
                            "phone1 socket must be closed when phone2 replaces it")
            self.assertIn(phone2.read_frame(timeout=4.0)["payload"], _ANNEXB_UNITS)

            code, out, err = runner.finish(timeout=15.0)
            self.assertEqual(err, "")
            self.assertEqual(code, 0, out)
            summary = json.loads(out)
            assert_summary_shape(self, summary)
            self.assertTrue(summary["ok"])
            self.assertEqual(summary["clients_total"], 2)
            self.assertEqual(summary["reconnects"], 1)
            self.assertTrue(summary["ever_client"])
            self.assertEqual(summary["client"]["hz"], 30)
            self.assertGreater(summary["frames_sent"], 0)
            connected = [e["detail"] for e in summary["events"]
                         if e["kind"] == "client_connected"]
            self.assertEqual(len(connected), 2)
            self.assertTrue(connected[0].endswith(" hz=60"))
            self.assertTrue(connected[1].endswith(" hz=30"))
            self.assertEqual(logs_count(summary, "上一路连接已断开，接受新连接"), 1)
            self.assertEqual(logs_count(summary, "手机已连接: "), 2)
            self.assertTrue(logs_contain(
                summary, "编码帧率 60 → 30 fps（对齐手机面板 30Hz）"
            ))
        finally:
            if phone1 is not None:
                phone1.close()
            if phone2 is not None:
                phone2.close()
            runner.cleanup()

    def test_session_cli_clean_disconnect_then_reconnect(self):
        tmp = _tempdir("dx-s3-reconnect-")
        replay = write_replay(tmp)
        port = free_port()
        runner = SessionRunner([
            "--replay", replay,
            "--port", str(port),
            "--duration", "2.8",
            "--fps", "60",
            "--width", "640",
            "--height", "480",
            "--no-match-phone",
            "--json",
            "--quiet",
        ])
        phone1 = None
        phone2 = None
        try:
            phone1 = Phone.connect(port, runner.proc)
            phone1.send_line("DXH1 60")
            header1 = phone1.read_header(timeout=4.0)
            self.assertEqual(header1["fps"], 60)
            self.assertIn(phone1.read_frame(timeout=4.0)["payload"], _ANNEXB_UNITS)
            phone1.close()
            phone1 = None
            time.sleep(0.5)

            phone2 = Phone.connect(port, runner.proc)
            phone2.send_line("DXH1 60")
            header2 = phone2.read_header(timeout=4.0)
            self.assertEqual(header2["fps"], 60)
            self.assertIn(phone2.read_frame(timeout=4.0)["payload"], _ANNEXB_UNITS)

            code, out, err = runner.finish(timeout=15.0)
            self.assertEqual(err, "")
            self.assertEqual(code, 0, out)
            summary = json.loads(out)
            assert_summary_shape(self, summary)
            self.assertTrue(summary["ok"])
            self.assertEqual(summary["clients_total"], 2)
            self.assertEqual(summary["reconnects"], 1)
            self.assertTrue(summary["ever_client"])
            self.assertEqual(summary["client"]["hz"], 60)
            kinds = event_kinds(summary)
            self.assertGreaterEqual(kinds.count("client_connected"), 2)
            self.assertGreaterEqual(kinds.count("client_disconnected"), 1)
            self.assertEqual(logs_count(summary, "手机已连接: "), 2)
            self.assertEqual(logs_count(summary, "上一路连接已断开，接受新连接"), 0)
        finally:
            if phone1 is not None:
                phone1.close()
            if phone2 is not None:
                phone2.close()
            runner.cleanup()

    def test_session_cli_die_after_recovers_capture(self):
        tmp = _tempdir("dx-s3-die-")
        replay = write_replay(tmp)
        port = free_port()
        runner = SessionRunner([
            "--replay", replay,
            "--port", str(port),
            "--duration", "2.0",
            "--fps", "60",
            "--width", "640",
            "--height", "480",
            "--die-after", "0.4",
            "--loop",
            "--no-match-phone",
            "--json",
            "--quiet",
        ])
        phone = None
        try:
            phone = Phone.connect(port, runner.proc)
            phone.send_line("DXH1 60")
            header = phone.read_header(timeout=4.0)
            self.assertEqual(header["fps"], 60)
            self.assertIn(phone.read_frame(timeout=4.0)["payload"], _ANNEXB_UNITS)

            code, out, err = runner.finish(timeout=15.0)
            self.assertEqual(err, "")
            self.assertEqual(code, 0, out)
            summary = json.loads(out)
            assert_summary_shape(self, summary)
            self.assertTrue(summary["ok"])
            self.assertEqual(summary["state"], "stopped")
            self.assertGreaterEqual(summary["recoveries"], 1)
            kinds = event_kinds(summary)
            self.assertIn("capture_lost", kinds)
            self.assertIn("capture_recovered", kinds)
            lost = [e for e in summary["events"] if e["kind"] == "capture_lost"]
            self.assertEqual(lost[0]["detail"], "采集进程已退出")
            recovered = [e for e in summary["events"] if e["kind"] == "capture_recovered"]
            self.assertTrue(recovered[0]["detail"].startswith("replay 640x480@"))
            self.assertGreater(summary["frames_sent"], 0)
            self.assertTrue(logs_contain(
                summary, "采集中断：采集进程已退出，正在重连采集…"
            ))
            self.assertTrue(logs_contain(summary, "  采集已恢复: replay  640x480@60"))
            self.assertFalse(logs_contain(summary, "画面尺寸变了"))
        finally:
            if phone is not None:
                phone.close()
            runner.cleanup()

    def test_session_cli_no_loop_replay_exhausts_before_phone_connects(self):
        tmp = _tempdir("dx-s3-noloop-")
        replay = write_replay(tmp)
        port = free_port()
        runner = SessionRunner([
            "--replay", replay,
            "--port", str(port),
            "--duration", "1.2",
            "--fps", "30",
            "--width", "640",
            "--height", "480",
            "--no-loop",
            "--no-match-phone",
            "--json",
            "--quiet",
        ])
        phone = None
        try:
            phone = Phone.connect(port, runner.proc)
            phone.send_line("DXH1 60")
            header = phone.read_header(timeout=4.0)
            self.assertEqual(header["fps"], 30)
            # The CLI captures from boot (capture_boot_wait is zero), so the
            # single-pass replay is exhausted before the phone connects.
            with self.assertRaises(EOFError):
                phone.read_frame(timeout=5.0)

            code, out, err = runner.finish(timeout=15.0)
            self.assertEqual(err, "")
            self.assertEqual(code, 0, out)
            summary = json.loads(out)
            assert_summary_shape(self, summary)
            self.assertTrue(summary["ok"])
            self.assertEqual(summary["frames_sent"], 0)
            self.assertEqual(summary["bytes_sent"], 0)
            self.assertEqual(summary["server"]["sent"], 0)
            self.assertEqual(summary["server"]["bytes"], 0)
            self.assertEqual(summary["dropped"], 0)
            self.assertEqual(summary["capture"]["frames"], 2)
            self.assertEqual(summary["capture"]["bytes"], len(REPLAY_BYTES))
            self.assertEqual(summary["recoveries"], 0)
            self.assertEqual(summary["clients_total"], 1)
            kinds = event_kinds(summary)
            started = [e for e in summary["events"] if e["kind"] == "capture_started"]
            self.assertEqual(len(started), 1)
            connected = [e for e in summary["events"] if e["kind"] == "client_connected"]
            self.assertEqual(len(connected), 1)
            self.assertLess(started[0]["at_ms"], connected[0]["at_ms"])
            self.assertNotIn("capture_lost", kinds)
            self.assertNotIn("capture_recovered", kinds)
        finally:
            if phone is not None:
                phone.close()
            runner.cleanup()


if __name__ == "__main__":
    unittest.main()
