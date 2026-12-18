# -*- coding: utf-8 -*-
'''Stage 6 (touch / dx-input) verification tests.

Offline tests (always run, no binary needed):
  * deterministic AUTH vectors per tools/tmp/stage6-contract.md section 1,
    recomputed independently with Python hmac/hashlib;
  * the old-Python reference harness (tools/tmp/stage6-touch/old_reference.py)
    self-check.

Binary tests (skipped cleanly when a dx-app binary is missing or does not yet
expose the ``input`` subcommand):
  * ``dx-app input auth-vector`` matches the Python vectors;
  * ``dx-app input map`` matches the old Python Injector tick mapping (<= 1 tick);
  * ``dx-app input serve --inject record`` driven over loopback TCP: legacy wire
    compat (DOWN/MOVE/UP/RCLICK/SCROLL/NOTICE), MOVE folding, double-tap,
    scroll accumulation, AUTH strict/compat/off + rate limit, single active
    connection takeover and stale EOF, watchdog/release/stop, split records,
    and a call-for-call record comparison against the old Python Injector for
    the same scripted sequence;
  * record mode never moves the real cursor and never runs the frozen check.

Conventions follow tests/test_bench_stage5.py.
'''
from __future__ import annotations

import ctypes
import hashlib
import hmac
import json
import os
import re
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time
import unittest

_ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
for _p in (_ROOT, os.path.join(_ROOT, 'tools', 'tmp', 'stage6-touch')):
    if _p not in sys.path:
        sys.path.insert(0, _p)

import old_reference as old  # noqa: E402


REC = struct.Struct('<BHHI')
AUTH_ACTION = 7
AUTH_CHALLENGE_X = 0xA001
AUTH_RESPONSE_X0 = 0xA101
AUTH_VERSION = 1
AUTH_PREFIX = b'DroidExtend touch auth v1'

SECRET_HEX = '000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f'
NONCE = 0x11223344
MSG_HEX = '44726f6964457874656e6420746f756368206175746820763144332211'
HMAC_HEX = 'f1025801822045d2e282f36783648e02b996c33ae82e92ef8d58d3dacc8d234f'
PROOF_HEX = 'f1025801822045d2e282f36783648e02'
CHALLENGE_HEX = '0701a0010044332211'
RESPONSE_HEX = ['0701a10100f1025801', '0702a10100822045d2', '0703a10100e282f367', '0704a1010083648e02']

SHA256_EMPTY = 'e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855'
SHA256_ABC = 'ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad'
RFC4231_CASE1 = 'b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7'

FLAG_ABS_MOVE = 0xC001
FLAG_LEFTDOWN = 0x0002
FLAG_LEFTUP = 0x0004
FLAG_RIGHTDOWN = 0x0008
FLAG_RIGHTUP = 0x0010
FLAG_WHEEL = 0x0800
FLAG_HWHEEL = 0x1000
WHEEL_POS = 120
WHEEL_NEG = (-120) & 0xFFFFFFFF

DEFAULT_DESKTOP = {'left': 0, 'top': 0, 'width': 2560, 'height': 1600}
DEFAULT_DESKTOP_STR = '0,0,2560,1600'
DEFAULT_RECT_STR = '0,0,2560,1600'

STATS_KEYS = {'events', 'clients', 'notices', 'received', 'merged', 'double_clicks',
              'rejected_auth', 'legacy_clients', 'authenticated_clients',
              'active_client', 'auth_mode'}

NOTICE_KINDS = {1: 'screen_off', 2: 'screen_on', 3: 'app_gone'}
NOTICE_TEXTS = {
    1: '手机熄屏了 —— 画面会停在最后一帧，点亮手机即可恢复',
    2: '手机亮屏了',
    3: '手机上的 DroidExtend 被系统关闭了 —— 投屏已中断',
}

LISTEN_RE = re.compile('触摸通道监听 127[.]0[.]0[.]1:([0-9]+)')


def notice_text(code):
    return NOTICE_TEXTS.get(code, '手机发来通知 %d' % code)


# ------------------------------------------------------------------ binary
def _candidate_binaries():
    env = os.environ.get('DX_APP_EXE') or os.environ.get('DX_APP_BIN')
    cands = []
    if env:
        cands.append(env)
    cands.append(os.path.join(_ROOT, 'rust', 'target', 'debug', 'dx-app.exe'))
    cands.append(os.path.join(_ROOT, 'rust', 'target', 'release', 'dx-app.exe'))
    return cands


def _find_dx_app():
    for path in _candidate_binaries():
        if path and os.path.isfile(path):
            return path
    return None


DX_APP = _find_dx_app()
SKIP_REASON = None
if DX_APP is None:
    SKIP_REASON = 'dx-app binary not built (rust/target/{debug,release}/dx-app.exe missing)'
else:
    try:
        _probe = subprocess.run([DX_APP, 'input', 'auth-vector', '--json'],
                                capture_output=True, text=True, encoding='utf-8',
                                errors='replace', timeout=20, check=False)
        if _probe.returncode != 0 or 'auth-vector' not in (_probe.stdout or ''):
            SKIP_REASON = ('dx-app at %s does not expose input CLI yet (rc=%s): %s'
                           % (DX_APP, _probe.returncode,
                              ((_probe.stdout or '') + (_probe.stderr or '')).strip()[:300]))
    except Exception as exc:  # pragma: no cover
        SKIP_REASON = 'dx-app input probe failed: %r' % (exc,)

needs_input = unittest.skipIf(SKIP_REASON is not None, SKIP_REASON or '')


# ------------------------------------------------------------------ helpers
def make_tmpdir(prefix):
    base = os.path.join(_ROOT, 'rust', 'target', 'test-tmp')
    os.makedirs(base, exist_ok=True)
    return tempfile.mkdtemp(prefix=prefix, dir=base)


def wire_record(rec):
    return REC.pack(*old.normalize_record(rec))


def records_bytes(recs):
    return b''.join(wire_record(r) for r in recs)


def auth_proof(secret, nonce):
    msg = AUTH_PREFIX + struct.pack('<I', nonce & 0xFFFFFFFF)
    return hmac.new(secret, msg, hashlib.sha256).digest()[:16]


def auth_challenge_record(nonce):
    return REC.pack(AUTH_ACTION, AUTH_CHALLENGE_X, AUTH_VERSION, nonce & 0xFFFFFFFF)


def auth_response_records(proof):
    out = []
    for i in range(4):
        chunk = bytes(proof[i * 4:i * 4 + 4]).ljust(4, b'\x00')
        out.append(REC.pack(AUTH_ACTION, AUTH_RESPONSE_X0 + i, AUTH_VERSION,
                            int.from_bytes(chunk, 'little')))
    return out


def flip_proof(proof, index, xor=0xFF):
    b = bytearray(proof)
    b[index * 4] ^= xor
    return bytes(b)


def rect_arg(rect):
    return '%d,%d,%d,%d' % (int(rect['left']), int(rect['top']), int(rect['width']), int(rect['height']))


def rect_dict(left, top, width, height):
    return {'left': left, 'top': top, 'width': width, 'height': height}


def assert_rect_equal(test, got, want, where=''):
    test.assertIsInstance(got, dict, '%s: rect is not an object: %r' % (where, got))
    for key in ('left', 'top', 'width', 'height'):
        test.assertIn(key, got, '%s: rect missing %s: %r' % (where, key, got))
        test.assertEqual(int(got[key]), int(want[key]), '%s: rect.%s got=%r want=%r' % (where, key, got, want))


def run_cli(args, timeout=30.0):
    assert DX_APP is not None
    cmd = [DX_APP] + [str(a) for a in args]
    return subprocess.run(cmd, capture_output=True, text=True, encoding='utf-8',
                          errors='replace', timeout=timeout, check=False)


def read_records(record_path):
    '''Read complete JSONL records from an InjectRecord file (tolerant of a partial trailing line).'''
    if not record_path or not os.path.exists(record_path):
        return []
    out = []
    try:
        with open(record_path, 'r', encoding='utf-8', errors='replace') as fh:
            for line in fh:
                line = line.strip()
                if not line:
                    continue
                try:
                    rec = json.loads(line)
                except ValueError:
                    break
                out.append(rec)
    except OSError:
        pass
    return out


def check_record_shape(recs):
    for i, rec in enumerate(recs):
        if not isinstance(rec, dict):
            raise AssertionError('record[%d] is not an object: %r' % (i, rec))
        if set(rec.keys()) != {'flags', 'dx', 'dy', 'data'}:
            raise AssertionError('record[%d] keys %r != flags/dx/dy/data: %r' % (i, sorted(rec.keys()), rec))
        for key in ('flags', 'dx', 'dy', 'data'):
            if not isinstance(rec[key], int) or isinstance(rec[key], bool):
                raise AssertionError('record[%d].%s is not an int: %r' % (i, key, rec))
    return recs


def wait_records(record_path, count, timeout=4.0):
    deadline = time.monotonic() + timeout
    recs = read_records(record_path)
    while len(recs) < count and time.monotonic() < deadline:
        time.sleep(0.01)
        recs = read_records(record_path)
    if len(recs) < count:
        raise AssertionError('timed out waiting for %d record(s) in %s; got %d: %r'
                             % (count, record_path, len(recs), recs))
    return check_record_shape(recs)


def normalize_expected_record(rec):
    return {'flags': int(rec['flags']) & 0xFFFFFFFF, 'dx': int(rec['dx']),
            'dy': int(rec['dy']), 'data': int(rec['data']) & 0xFFFFFFFF}


def compare_records(test, got, want, allow_tick=1, context=''):
    got = check_record_shape(got)
    if len(got) != len(want):
        test.fail('%s: record count got=%d want=%d\n  got =%r\n  want=%r'
                  % (context, len(got), len(want), got, [normalize_expected_record(r) for r in want]))
    for i, (g, w_raw) in enumerate(zip(got, want)):
        w = normalize_expected_record(w_raw)
        where = '%s record[%d]: got=%r want=%r' % (context, i, g, w)
        test.assertEqual(g['flags'], w['flags'], 'flags mismatch at ' + where)
        is_move = (w['flags'] & 0x8001) == 0x8001
        if is_move:
            test.assertLessEqual(abs(g['dx'] - w['dx']), allow_tick, 'dx mismatch at ' + where)
            test.assertLessEqual(abs(g['dy'] - w['dy']), allow_tick, 'dy mismatch at ' + where)
        else:
            test.assertEqual(g['dx'], w['dx'], 'dx mismatch at ' + where)
            test.assertEqual(g['dy'], w['dy'], 'dy mismatch at ' + where)
        test.assertEqual(g['data'], w['data'], 'data mismatch at ' + where)


def reset_lines(logs):
    return [l for l in logs if isinstance(l, str) and l.startswith('触摸手势已被重置')]


def filtered_logs(logs, extra_texts=()):
    texts = set(extra_texts)
    out = []
    for line in logs:
        if isinstance(line, str) and (line.startswith('触摸手势已被重置') or line in texts):
            out.append(line)
    return out


# --------------------------------------------------------------- old oracle
def oracle_run(script, desktop=None, rect=None, double_click_ms=500, stuck_after=0.2,
               device=None, win_display=None):
    desktop = dict(desktop or DEFAULT_DESKTOP)
    rect = dict(rect or DEFAULT_DESKTOP)
    with old.OldTouchHarness(desktop, rect, device=device, double_click_ms=double_click_ms,
                             stuck_after=stuck_after, win_display=win_display) as harness:
        return harness.run_script(script)


def oracle_with_checkpoints(script, desktop=None, rect=None, double_click_ms=500,
                            stuck_after=0.2, device=None, win_display=None):
    desktop = dict(desktop or DEFAULT_DESKTOP)
    rect = dict(rect or DEFAULT_DESKTOP)
    with old.OldTouchHarness(desktop, rect, device=device, double_click_ms=double_click_ms,
                             stuck_after=stuck_after, win_display=win_display) as harness:
        checkpoints = []
        res = None
        for op in script:
            res = harness.run_script([op])
            if op[0] in ('send', 'disconnect'):
                checkpoints.append(len(res['records']))
        return res, checkpoints


def drive_script(port, script, record_path=None, checkpoints=None):
    '''Replay a reference script against dx-app input serve over TCP.

    Each ('send', recs) is one TCP write; ('wait', s) is a real sleep;
    ('disconnect',) closes the socket.  Returns the still-open client (or None).
    '''
    client = None
    ci = 0
    for op in script:
        kind = op[0]
        if kind == 'send':
            if client is None:
                client = WireClient(port)
            client.send_records(op[1])
            if checkpoints is not None:
                target = checkpoints[ci]
                ci += 1
                if target > 0:
                    wait_records(record_path, target, timeout=3.0)
                time.sleep(0.01)
        elif kind == 'wait':
            time.sleep(float(op[1]))
        elif kind == 'disconnect':
            if client is not None:
                client.close()
                client = None
            if checkpoints is not None:
                target = checkpoints[ci]
                ci += 1
                wait_records(record_path, target, timeout=3.0) if target > 0 else time.sleep(0.01)
        elif kind in ('watchdog', 'release'):
            time.sleep(0.01)
        else:
            raise ValueError('unsupported script op %r' % (op,))
    return client


# --------------------------------------------------------------- wire client
class WireClient(object):
    def __init__(self, port, timeout=3.0):
        self.sock = socket.create_connection(('127.0.0.1', int(port)), timeout=timeout)
        self._closed = False

    def send_raw(self, data):
        self.sock.sendall(data)

    def send_records(self, recs):
        self.sock.sendall(records_bytes(recs))

    def read_exact(self, n, timeout=3.0):
        buf = bytearray()
        deadline = time.monotonic() + timeout
        while len(buf) < n:
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                break
            self.sock.settimeout(min(remaining, 0.2))
            try:
                chunk = self.sock.recv(n - len(buf))
            except socket.timeout:
                continue
            except OSError:
                break
            if not chunk:
                break
            buf.extend(chunk)
        return bytes(buf)

    def expect_closed(self, timeout=3.0):
        '''Wait for server EOF.  Returns (closed, leftover_bytes_read_before_eof).'''
        deadline = time.monotonic() + timeout
        data = bytearray()
        eof = False
        while time.monotonic() < deadline:
            remaining = deadline - time.monotonic()
            self.sock.settimeout(min(max(remaining, 0.01), 0.2))
            try:
                chunk = self.sock.recv(4096)
            except socket.timeout:
                continue
            except OSError:
                eof = True
                break
            if not chunk:
                eof = True
                break
            data.extend(chunk)
        return eof, bytes(data)

    def close(self):
        if not self._closed:
            self._closed = True
            try:
                self.sock.close()
            except OSError:
                pass


class ServeSession(object):
    '''Runs `dx-app input serve --port 0 --json ...` and captures logs + summary.'''

    def __init__(self, args, timeout=25.0):
        self.args = [str(a) for a in args]
        self.timeout = timeout
        self.proc = None
        self.cmd = None
        self.port = None
        self.listen_line = None
        self.stdout_lines = []
        self.stderr_lines = []
        self._listen_evt = threading.Event()
        self._threads = []

    def start(self, listen_timeout=10.0):
        self.cmd = [DX_APP, 'input', 'serve', '--port', '0', '--json'] + self.args
        self.proc = subprocess.Popen(self.cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                     text=True, encoding='utf-8', errors='replace', bufsize=1)
        for stream, pump in ((self.proc.stderr, self._pump_stderr), (self.proc.stdout, self._pump_stdout)):
            t = threading.Thread(target=pump, args=(stream,), daemon=True)
            t.start()
            self._threads.append(t)
        deadline = time.monotonic() + listen_timeout
        while time.monotonic() < deadline:
            if self._listen_evt.wait(0.05):
                break
            if self.proc.poll() is not None:
                break
        if self.port is None:
            self.wait(timeout=2.0)
            raise AssertionError('input serve did not announce its listen line; rc=%r\nstderr=%r\nstdout=%r'
                                 % (self.proc.returncode, self.stderr_text, self.stdout_text))
        return self

    def _pump_stderr(self, stream):
        try:
            for line in stream:
                line = line.rstrip('\r\n')
                self.stderr_lines.append(line)
                m = LISTEN_RE.search(line)
                if m and self.port is None:
                    self.listen_line = line
                    self.port = int(m.group(1))
                    self._listen_evt.set()
        except Exception:
            pass

    def _pump_stdout(self, stream):
        try:
            for line in stream:
                self.stdout_lines.append(line.rstrip('\r\n'))
        except Exception:
            pass

    def wait(self, timeout=None):
        timeout = self.timeout if timeout is None else float(timeout)
        if self.proc is None:
            raise AssertionError('session not started')
        try:
            rc = self.proc.wait(timeout=timeout)
        except subprocess.TimeoutExpired:
            self.proc.kill()
            try:
                self.proc.wait(timeout=5.0)
            except subprocess.TimeoutExpired:
                pass
            for t in self._threads:
                t.join(timeout=1.0)
            raise AssertionError('input serve did not exit within %.1fs; stderr=%r stdout=%r'
                                 % (timeout, self.stderr_text, self.stdout_text))
        for t in self._threads:
            t.join(timeout=2.0)
        return rc

    @property
    def stdout_text(self):
        return '\n'.join(self.stdout_lines)

    @property
    def stderr_text(self):
        return '\n'.join(self.stderr_lines)

    def close(self):
        if self.proc is not None and self.proc.poll() is None:
            try:
                self.proc.kill()
                self.proc.wait(timeout=3.0)
            except Exception:
                pass
        for t in self._threads:
            t.join(timeout=1.0)


# ================================================================ test cases
class ReferenceHarnessTests(unittest.TestCase):
    '''The old-Python reference harness itself (no binary required).'''

    def test_old_reference_baseline(self):
        checks = old.baseline_checks()
        failures = [c for c in checks if not c[1]]
        self.assertFalse(failures, 'old_reference baseline failures: %r' % (failures,))
        self.assertGreaterEqual(len(checks), 40)


class AuthVectorTests(unittest.TestCase):
    '''Deterministic AUTH vectors, recomputed independently in Python.'''

    def test_contract_vector_python(self):
        secret = bytes(range(32))
        self.assertEqual(secret.hex(), SECRET_HEX)
        msg = AUTH_PREFIX + struct.pack('<I', NONCE)
        self.assertEqual(msg.hex(), MSG_HEX)
        full = hmac.new(secret, msg, hashlib.sha256).hexdigest()
        self.assertEqual(full, HMAC_HEX)
        self.assertEqual(full[:32], PROOF_HEX)
        proof = bytes.fromhex(PROOF_HEX)
        self.assertEqual(auth_proof(secret, NONCE), proof)
        challenge = auth_challenge_record(NONCE)
        self.assertEqual(challenge.hex(), CHALLENGE_HEX)
        self.assertEqual(challenge, REC.pack(7, 0xA001, 1, 0x11223344))
        responses = auth_response_records(proof)
        self.assertEqual([r.hex() for r in responses], RESPONSE_HEX)
        for i, rec in enumerate(responses):
            action, x, y, z = REC.unpack(rec)
            self.assertEqual((action, x, y), (7, 0xA101 + i, 1))
            self.assertEqual(z, int.from_bytes(proof[i * 4:i * 4 + 4], 'little'))

    def test_standard_sha256_hmac_vectors(self):
        self.assertEqual(hashlib.sha256(b'').hexdigest(), SHA256_EMPTY)
        self.assertEqual(hashlib.sha256(b'abc').hexdigest(), SHA256_ABC)
        key = bytes([0x0b]) * 20
        self.assertEqual(hmac.new(key, b'Hi There', hashlib.sha256).hexdigest(), RFC4231_CASE1)
        self.assertEqual(hmac.new(secret_bytes(), AUTH_PREFIX + struct.pack('<I', NONCE), hashlib.sha256).hexdigest(), HMAC_HEX)

    @needs_input
    def test_cli_auth_vector_defaults(self):
        proc = run_cli(['input', 'auth-vector', '--json'])
        self.assertEqual(proc.returncode, 0, 'stdout=%r stderr=%r' % (proc.stdout, proc.stderr))
        data = json.loads(proc.stdout)
        self.assertIs(data.get('ok'), True, data)
        self.assertEqual(data.get('command'), 'auth-vector', data)
        self.assertEqual(str(data['secret_hex']).lower(), SECRET_HEX)
        self.assertEqual(int(data['nonce']), NONCE)
        self.assertEqual(str(data['nonce_hex']).lower(), '11223344')
        self.assertEqual(str(data['message_hex']).lower(), MSG_HEX)
        self.assertEqual(str(data['hmac_hex']).lower(), HMAC_HEX)
        self.assertEqual(str(data['proof_hex']).lower(), PROOF_HEX)
        self.assertEqual(str(data['challenge_hex']).lower(), CHALLENGE_HEX)
        self.assertEqual([str(h).lower() for h in data['response_hex']], RESPONSE_HEX)

    @needs_input
    def test_cli_auth_vector_custom(self):
        secret = hashlib.sha256(b'stage6 touch custom secret').digest()
        nonce = 3735928559  # 0xdeadbeef
        proc = run_cli(['input', 'auth-vector', '--secret', secret.hex(), '--nonce', str(nonce), '--json'])
        self.assertEqual(proc.returncode, 0, 'stdout=%r stderr=%r' % (proc.stdout, proc.stderr))
        data = json.loads(proc.stdout)
        self.assertIs(data.get('ok'), True, data)
        proof = auth_proof(secret, nonce)
        msg = AUTH_PREFIX + struct.pack('<I', nonce)
        self.assertEqual(str(data['secret_hex']).lower(), secret.hex())
        self.assertEqual(int(data['nonce']), nonce)
        self.assertEqual(str(data['nonce_hex']).lower(), 'deadbeef')
        self.assertEqual(str(data['message_hex']).lower(), msg.hex())
        self.assertEqual(str(data['hmac_hex']).lower(), hmac.new(secret, msg, hashlib.sha256).hexdigest())
        self.assertEqual(str(data['proof_hex']).lower(), proof.hex())
        self.assertEqual(str(data['challenge_hex']).lower(), auth_challenge_record(nonce).hex())
        self.assertEqual([str(h).lower() for h in data['response_hex']],
                         [r.hex() for r in auth_response_records(proof)])


def secret_bytes():
    return bytes(range(32))


@needs_input
class InputCliTests(unittest.TestCase):
    maxDiff = None

    MAP_CASES = [
        (rect_dict(0, 0, 2560, 1600), rect_dict(0, 0, 2560, 1600),
         [(0, 0), (32768, 32768), (65535, 65535), (12345, 54321)]),
        (rect_dict(0, 0, 3840, 2160), rect_dict(100, 80, 1280, 720),
         [(0, 0), (65535, 65535), (32768, 32768), (1000, 2000), (12345, 54321), (65535, 0), (0, 65535)]),
        (rect_dict(-1920, -200, 3840, 1280), rect_dict(-1800, -100, 1280, 720),
         [(0, 0), (32768, 32768), (65535, 65535), (50000, 1000)]),
        (rect_dict(0, 0, 1920, 1080), rect_dict(-200, 100, 2400, 1400),
         [(0, 0), (65535, 65535), (32768, 32768), (1000, 1000)]),
        (rect_dict(0, 0, 100, 100), rect_dict(10, 20, 1, 1),
         [(0, 0), (32768, 32768), (65535, 65535)]),
    ]

    def _map(self, nx, ny, rect=None, desktop=None):
        args = ['input', 'map', '--nx', str(nx), '--ny', str(ny), '--json']
        if rect is not None:
            args += ['--rect', rect_arg(rect)]
        if desktop is not None:
            args += ['--desktop', rect_arg(desktop)]
        proc = run_cli(args)
        self.assertEqual(proc.returncode, 0, 'input map rc=%s stdout=%r stderr=%r'
                         % (proc.returncode, proc.stdout, proc.stderr))
        try:
            data = json.loads(proc.stdout)
        except ValueError:
            self.fail('input map stdout is not JSON: %r' % (proc.stdout,))
        self.assertIs(data.get('ok'), True, data)
        self.assertEqual(data.get('command'), 'map', data)
        return data

    def test_map_matches_old_injector(self):
        checked = 0
        for desktop, rect, points in self.MAP_CASES:
            for nx, ny in points:
                with self.subTest(desktop=rect_arg(desktop), rect=rect_arg(rect), nx=nx, ny=ny):
                    data = self._map(nx, ny, rect=rect, desktop=desktop)
                    want = old.map_point(desktop, rect, nx, ny)
                    self.assertEqual(int(data['nx']), nx)
                    self.assertEqual(int(data['ny']), ny)
                    assert_rect_equal(self, data.get('desktop'), desktop, 'desktop')
                    assert_rect_equal(self, data.get('rect'), rect, 'rect')
                    self.assertIsInstance(data.get('x'), (int, float))
                    self.assertIsInstance(data.get('y'), (int, float))
                    self.assertIsInstance(data.get('screen_x'), (int, float))
                    self.assertIsInstance(data.get('screen_y'), (int, float))
                    self.assertIsInstance(data.get('dx'), int)
                    self.assertIsInstance(data.get('dy'), int)
                    self.assertGreaterEqual(data['dx'], 0)
                    self.assertLessEqual(data['dx'], 65535)
                    self.assertGreaterEqual(data['dy'], 0)
                    self.assertLessEqual(data['dy'], 65535)
                    self.assertLessEqual(abs(data['screen_x'] - want['x']), 1e-6,
                                         'screen_x got=%r want=%r' % (data['screen_x'], want['x']))
                    self.assertLessEqual(abs(data['screen_y'] - want['y']), 1e-6,
                                         'screen_y got=%r want=%r' % (data['screen_y'], want['y']))
                    self.assertLessEqual(abs(data['x'] - want['x']), 1.0,
                                         'x got=%r want=%r' % (data['x'], want['x']))
                    self.assertLessEqual(abs(data['y'] - want['y']), 1.0,
                                         'y got=%r want=%r' % (data['y'], want['y']))
                    self.assertLessEqual(abs(data['dx'] - want['dx']), 1,
                                         'dx got=%r want=%r' % (data['dx'], want['dx']))
                    self.assertLessEqual(abs(data['dy'] - want['dy']), 1,
                                         'dy got=%r want=%r' % (data['dy'], want['dy']))
                    checked += 1
        self.assertGreaterEqual(checked, 20)

    def test_desktop_command(self):
        proc = run_cli(['input', 'desktop', '--json'])
        self.assertEqual(proc.returncode, 0, 'stdout=%r stderr=%r' % (proc.stdout, proc.stderr))
        data = json.loads(proc.stdout)
        self.assertIs(data.get('ok'), True, data)
        self.assertEqual(data.get('command'), 'desktop', data)
        self.assertIn('physical', data)
        self.assertIn('virtual', data)
        for key in ('physical', 'virtual'):
            val = data[key]
            if val is not None:
                assert_rect_equal(self, val, val, key)
                self.assertGreater(int(val.get('width', 0)), 0, '%s=%r' % (key, val))
                self.assertGreater(int(val.get('height', 0)), 0, '%s=%r' % (key, val))
        self.assertTrue(data['physical'] is not None or data['virtual'] is not None,
                        'expected at least one desktop rectangle on Windows: %r' % (data,))

    def test_map_default_rect(self):
        dproc = run_cli(['input', 'desktop', '--json'])
        self.assertEqual(dproc.returncode, 0, dproc.stderr)
        dinfo = json.loads(dproc.stdout)
        if dinfo.get('virtual') is None and dinfo.get('physical') is None:
            self.skipTest('no usable desktop in this session: %r' % (dinfo,))
        desktop = rect_dict(0, 0, 2560, 1600)
        data = self._map(12345, 54321, rect=None, desktop=desktop)
        assert_rect_equal(self, data.get('desktop'), desktop, 'desktop override')
        rect = data.get('rect')
        self.assertIsInstance(rect, dict, 'default rect should be reported: %r' % (data,))
        self.assertGreater(int(rect['width']), 0, rect)
        self.assertGreater(int(rect['height']), 0, rect)
        want = old.map_point(desktop, rect, 12345, 54321)
        self.assertLessEqual(abs(data['screen_x'] - want['x']), 1e-6)
        self.assertLessEqual(abs(data['screen_y'] - want['y']), 1e-6)
        self.assertLessEqual(abs(data['dx'] - want['dx']), 1)
        self.assertLessEqual(abs(data['dy'] - want['dy']), 1)

    def test_help_and_usage_errors(self):
        proc = run_cli(['input', 'help'])
        self.assertEqual(proc.returncode, 0, 'input help rc=%s out=%r err=%r' % (proc.returncode, proc.stdout, proc.stderr))
        text = proc.stdout + proc.stderr
        for word in ('serve', 'map', 'desktop', 'auth-vector'):
            self.assertIn(word, text, 'input help missing %r: %r' % (word, text))
        for word in ('--auth', '--inject', '--record', '--rect', '--desktop', '--port', '--duration'):
            self.assertIn(word, text, 'input help missing option %r: %r' % (word, text))
        proc = run_cli(['input', 'serve', '--help'])
        self.assertEqual(proc.returncode, 0, 'serve --help rc=%s' % (proc.returncode,))
        text = proc.stdout + proc.stderr
        for word in ('serve', '--inject', '--record', '--port', '--duration'):
            self.assertIn(word, text, 'serve --help missing %r: %r' % (word, text))
        tmp = make_tmpdir('stage6-touch-usage-')
        self.addCleanup(shutil.rmtree, tmp, True)
        rec = os.path.join(tmp, 'never.jsonl')
        proc = run_cli(['input', 'serve', '--port', '0', '--duration', '0.2', '--inject', 'null',
                        '--record', rec, '--json'], timeout=15)
        self.assertEqual(proc.returncode, 2, '--record without --inject record: rc=%s out=%r err=%r'
                         % (proc.returncode, proc.stdout, proc.stderr))
        self.assertIn('record', (proc.stdout + proc.stderr).lower())
        self.assertFalse(os.path.exists(rec), 'usage error must not create the record file')
        proc = run_cli(['input', 'serve', '--port', '0', '--duration', '0.2', '--inject', 'record', '--json'], timeout=15)
        self.assertEqual(proc.returncode, 2, '--inject record without --record: rc=%s out=%r err=%r'
                         % (proc.returncode, proc.stdout, proc.stderr))
        self.assertIn('record', (proc.stdout + proc.stderr).lower())


# --------------------------------------------------------------- serve tests
class ServeTestBase(unittest.TestCase):
    maxDiff = None

    def setUp(self):
        self.tmp = make_tmpdir('stage6-touch-serve-')
        self.addCleanup(shutil.rmtree, self.tmp, True)

    def _serve(self, args, record=None, timeout=25.0):
        full = list(args)
        record_path = None
        if record is not None:
            record_path = os.path.join(self.tmp, record)
            full = ['--inject', 'record', '--record', record_path] + full
        session = ServeSession(full, timeout=timeout)
        self.addCleanup(session.close)
        session.start()
        return session, record_path

    def _finish(self, session, auth=None, inject=None, timeout=None):
        rc = session.wait(timeout=timeout)
        self.assertEqual(rc, 0, 'input serve rc=%r\nstderr=%s\nstdout=%s'
                         % (rc, session.stderr_text, session.stdout_text))
        self.assertTrue(session.stdout_text.strip(),
                        'missing JSON summary on stdout; stderr=%s' % session.stderr_text)
        try:
            summary = json.loads(session.stdout_text)
        except ValueError:
            self.fail('stdout is not JSON: %r' % (session.stdout_text,))
        if not isinstance(summary.get('logs'), list):
            summary['logs'] = [line.strip() for line in session.stderr_lines if line.strip()]
        self._validate_summary(summary, session, auth=auth, inject=inject)
        return summary

    def _validate_summary(self, summary, session, auth=None, inject=None):
        self.assertIsInstance(summary, dict)
        self.assertIs(summary.get('ok'), True, 'summary.ok: %r' % (summary,))
        self.assertEqual(summary.get('command'), 'serve', summary.get('command'))
        self.assertEqual(summary.get('port'), session.port, 'summary.port: %r' % (summary,))
        self.assertIsInstance(summary.get('duration_ms'), int, 'duration_ms: %r' % (summary.get('duration_ms'),))
        self.assertGreaterEqual(summary['duration_ms'], 0)
        if auth is not None:
            self.assertEqual(str(summary.get('auth', '')).lower(), auth,
                             'summary.auth: %r' % (summary.get('auth'),))
        if inject is not None:
            self.assertEqual(str(summary.get('inject', '')).lower(), inject,
                             'summary.inject: %r' % (summary.get('inject'),))
        stats = summary.get('stats')
        self.assertIsInstance(stats, dict, 'stats missing: %r' % (summary,))
        self.assertEqual(set(stats.keys()), STATS_KEYS, 'stats keys sorted: %r' % (sorted(stats.keys()),))
        for key in ('events', 'clients', 'notices', 'received', 'merged', 'double_clicks',
                    'rejected_auth', 'legacy_clients', 'authenticated_clients'):
            self.assertIsInstance(stats[key], int, 'stats.%s: %r' % (key, stats[key]))
            self.assertNotIsInstance(stats[key], bool)
        active_client = stats.get('active_client')
        self.assertTrue(active_client is None or (isinstance(active_client, str) and active_client),
                        'active_client should be null or an address string (snapshot is taken after stop): %r'
                        % (active_client,))
        mode = str(stats.get('auth_mode', '')).lower()
        self.assertIn(mode, ('off', 'compat', 'strict'), 'stats.auth_mode: %r' % (stats.get('auth_mode'),))
        if auth is not None:
            self.assertEqual(mode, auth, 'stats.auth_mode: %r' % (stats.get('auth_mode'),))
        notices = summary.get('notices')
        self.assertIsInstance(notices, list, 'notices: %r' % (notices,))
        for n in notices:
            self.assertIsInstance(n, dict, 'notice entry: %r' % (n,))
            for key in ('code', 'kind', 'message'):
                self.assertIn(key, n, 'notice missing %s: %r' % (key, n))
            self.assertIsInstance(n['code'], int, n)
            self.assertEqual(n['kind'], NOTICE_KINDS.get(n['code'], 'other'),
                             'notice kind for code %r: %r' % (n['code'], n))
            self.assertEqual(n['message'], notice_text(n['code']),
                             'notice message for code %r: %r' % (n['code'], n))
        logs = summary.get('logs')
        self.assertIsInstance(logs, list, 'summary.logs must be a list: %r' % (logs,))
        for line in logs:
            self.assertIsInstance(line, str, 'log line: %r' % (line,))
        self.assertIn('触摸通道监听 127.0.0.1:%d' % session.port, session.stderr_text,
                      'listen log line missing from stderr: %r' % session.stderr_text)


@needs_input
class InputServeProtocolTests(ServeTestBase):
    def _serve_default(self, extra, record, duration):
        return self._serve(['--auth', 'off', '--desktop', DEFAULT_DESKTOP_STR,
                            '--rect', DEFAULT_RECT_STR] + list(extra) + ['--duration', str(duration)],
                           record=record)

    def test_equivalence_with_old_reference(self):
        script = old.equivalence_script()
        oracle, checkpoints = oracle_with_checkpoints(script, stuck_after=0.2)
        session, rec_path = self._serve_default(
            ['--double-click-ms', '500', '--stuck-after', '0.2', '--watchdog-ms', '60000'],
            'equivalence.jsonl', 2.6)
        client = drive_script(session.port, script, rec_path, checkpoints)
        self.assertIsNone(client, 'script ends with disconnect')
        got = wait_records(rec_path, checkpoints[-1], timeout=4.0)
        summary = self._finish(session, auth='off', inject='record', timeout=12.0)
        self.assertEqual(len(got), checkpoints[-1], 'unexpected extra records: %r' % (got[checkpoints[-1]:],))
        compare_records(self, got, oracle['records'], allow_tick=1, context='equivalence')
        stats = summary['stats']
        want_stats = oracle['stats_normalized']
        self.assertEqual(stats['events'], want_stats['events'], stats)
        self.assertEqual(stats['received'], want_stats['received'], stats)
        self.assertEqual(stats['merged'], want_stats['merged'], stats)
        self.assertEqual(stats['double_clicks'], want_stats['double_clicks'], stats)
        self.assertEqual(stats['notices'], want_stats['notices'], stats)
        self.assertEqual(stats['rejected_auth'], 0, stats)
        self.assertEqual(stats['legacy_clients'], 0, stats)
        self.assertEqual(stats['authenticated_clients'], 0, stats)
        self.assertEqual(stats['clients'], 1, stats)
        self.assertEqual([n['code'] for n in summary['notices']],
                         [n['code'] for n in oracle['notices']], summary['notices'])
        self.assertEqual([n['message'] for n in summary['notices']],
                         [n['message'] for n in oracle['notices']])
        notice_texts = [n['message'] for n in oracle['notices']]
        self.assertEqual(filtered_logs(summary['logs'], notice_texts),
                         filtered_logs(oracle['logs'], notice_texts),
                         'reset/notice logs differ from old reference:\n  rust=%r\n  old =%r'
                         % (summary['logs'], oracle['logs']))
        self.assertIn('触摸通道已断开', summary['logs'])
        if summary.get('rect') is not None:
            assert_rect_equal(self, summary['rect'], DEFAULT_DESKTOP, 'summary.rect')
        if summary.get('desktop') is not None:
            assert_rect_equal(self, summary['desktop'], DEFAULT_DESKTOP, 'summary.desktop')

    def test_move_folding(self):
        script = [('send', [('down', 1000, 2000), ('move', 3000, 4000), ('move', 65535, 65535),
                            ('move', 1234, 5678), ('up', 1234, 5678)])]
        oracle, checkpoints = oracle_with_checkpoints(script)
        session, rec_path = self._serve_default([], 'folding.jsonl', 0.9)
        client = drive_script(session.port, script, rec_path, checkpoints)
        client.close()
        got = wait_records(rec_path, checkpoints[-1])
        summary = self._finish(session, auth='off', inject='record', timeout=8.0)
        compare_records(self, got, oracle['records'], allow_tick=1, context='folding')
        self.assertEqual([r['flags'] for r in got],
                         [FLAG_ABS_MOVE, FLAG_LEFTDOWN, FLAG_ABS_MOVE, FLAG_ABS_MOVE, FLAG_LEFTUP])
        stats = summary['stats']
        self.assertEqual(stats['received'], 5, stats)
        self.assertEqual(stats['merged'], 2, stats)
        self.assertEqual(stats['events'], 3, stats)

    def test_double_click_timing(self):
        script = [
            ('send', [('down', 40000, 50000), ('up', 40000, 50000)]),
            ('wait', 0.03),
            ('send', [('down', 40500, 49700), ('up', 40500, 49700)]),
            ('wait', 0.6),
            ('send', [('down', 40500, 49700), ('up', 40500, 49700)]),
            ('wait', 0.05),
            ('send', [('down', 10000, 10000), ('move', 11000, 10000), ('up', 11000, 10000)]),
            ('wait', 0.05),
            ('send', [('down', 11000, 10000), ('up', 11000, 10000)]),
        ]
        oracle, checkpoints = oracle_with_checkpoints(script, double_click_ms=500)
        session, rec_path = self._serve_default(
            ['--double-click-ms', '500', '--stuck-after', '30', '--watchdog-ms', '60000'],
            'doubleclick.jsonl', 1.9)
        client = drive_script(session.port, script, rec_path, checkpoints)
        client.close()
        got = wait_records(rec_path, checkpoints[-1])
        summary = self._finish(session, auth='off', inject='record', timeout=8.0)
        compare_records(self, got, oracle['records'], allow_tick=1, context='double-click')
        self.assertEqual(summary['stats']['double_clicks'], 1, summary['stats'])
        self.assertEqual(oracle['stats_normalized']['double_clicks'], 1, oracle['stats'])
        self.assertEqual(reset_lines(summary['logs']), [], summary['logs'])

    def test_scroll_accumulation_and_drag_ignore(self):
        script = []
        for batch in old.scroll_script_batches():
            script += [('send', batch), ('wait', 0.02)]
        script += [
            ('send', [('down', 5000, 5000)]), ('wait', 0.05),
            ('send', [('scroll', 0, 100)]), ('wait', 0.05),
            ('send', [('up', 5000, 5000)]), ('wait', 0.05),
        ]
        oracle, checkpoints = oracle_with_checkpoints(script, stuck_after=0.2)
        session, rec_path = self._serve_default(
            ['--stuck-after', '0.2', '--watchdog-ms', '60000'], 'scroll.jsonl', 1.3)
        client = drive_script(session.port, script, rec_path, checkpoints)
        client.close()
        got = wait_records(rec_path, checkpoints[-1])
        summary = self._finish(session, auth='off', inject='record', timeout=8.0)
        compare_records(self, got, oracle['records'], allow_tick=1, context='scroll')
        wheels = [r['data'] for r in got if r['flags'] == FLAG_WHEEL]
        hwheels = [r['data'] for r in got if r['flags'] == FLAG_HWHEEL]
        self.assertEqual(wheels, [WHEEL_POS, WHEEL_POS, WHEEL_NEG, WHEEL_NEG, WHEEL_POS],
                         'WHEEL sequence: %r' % (got,))
        # Batch 7 adds only 35 horizontal units on top of a -5 carry (30 < 40), so the
        # 4th HWHEEL notch is never reached: +120, -120, +120 (verified against the old
        # Python oracle through compare_records above).
        self.assertEqual(hwheels, [WHEEL_POS, WHEEL_NEG, WHEEL_POS],
                         'HWHEEL sequence: %r' % (got,))
        self.assertEqual(reset_lines(summary['logs']), [], summary['logs'])

    def test_held_past_stuck_scroll_release(self):
        script = old.gesture_held_scroll_release(nx=6000, ny=6000, wait_after=0.35) + [('wait', 0.05)]
        oracle, checkpoints = oracle_with_checkpoints(script, stuck_after=0.2)
        session, rec_path = self._serve_default(
            ['--stuck-after', '0.2', '--watchdog-ms', '60000'], 'stuck.jsonl', 1.1)
        client = drive_script(session.port, script, rec_path, checkpoints)
        client.close()
        got = wait_records(rec_path, checkpoints[-1])
        summary = self._finish(session, auth='off', inject='record', timeout=8.0)
        compare_records(self, got, oracle['records'], allow_tick=1, context='stuck-scroll')
        self.assertEqual([r['flags'] for r in got],
                         [FLAG_ABS_MOVE, FLAG_LEFTDOWN, FLAG_LEFTUP, FLAG_WHEEL, FLAG_WHEEL])
        self.assertEqual([r['data'] for r in got if r['flags'] == FLAG_WHEEL], [WHEEL_POS, WHEEL_POS])
        self.assertEqual(reset_lines(summary['logs']),
                         ['触摸手势已被重置（按住超过 0 秒没有动作）'], summary['logs'])

    def test_watchdog_release(self):
        rust_script = [('send', [('down', 7000, 7000)]), ('wait', 0.55),
                       ('send', [('up', 7100, 7100)])]
        oracle_script = [('send', [('down', 7000, 7000)]), ('wait', 0.55), ('watchdog',),
                         ('send', [('up', 7100, 7100)])]
        oracle, checkpoints = oracle_with_checkpoints(oracle_script, stuck_after=0.15)
        session, rec_path = self._serve_default(
            ['--stuck-after', '0.15', '--watchdog-ms', '50'], 'watchdog.jsonl', 1.4)
        client = drive_script(session.port, rust_script, rec_path, checkpoints)
        client.close()
        got = wait_records(rec_path, checkpoints[-1])
        summary = self._finish(session, auth='off', inject='record', timeout=8.0)
        compare_records(self, got, oracle['records'], allow_tick=1, context='watchdog')
        self.assertEqual([r['flags'] for r in got],
                         [FLAG_ABS_MOVE, FLAG_LEFTDOWN, FLAG_LEFTUP, FLAG_ABS_MOVE, FLAG_LEFTUP])
        self.assertEqual(reset_lines(summary['logs']),
                         ['触摸手势已被重置（手机长时间没有动作）'], summary['logs'])

    def test_disconnect_releases_held_press(self):
        script = [('send', [('down', 7000, 7000)]), ('wait', 0.08), ('disconnect',)]
        oracle, checkpoints = oracle_with_checkpoints(script)
        session, rec_path = self._serve_default([], 'disconnect.jsonl', 0.9)
        client = drive_script(session.port, script, rec_path, checkpoints)
        self.assertIsNone(client)
        got = wait_records(rec_path, checkpoints[-1])
        summary = self._finish(session, auth='off', inject='record', timeout=8.0)
        compare_records(self, got, oracle['records'], allow_tick=1, context='disconnect')
        self.assertEqual([r['flags'] for r in got], [FLAG_ABS_MOVE, FLAG_LEFTDOWN, FLAG_LEFTUP])
        self.assertIn('触摸通道已断开', summary['logs'])
        self.assertEqual(reset_lines(summary['logs']), ['触摸手势已被重置（手机断开）'], summary['logs'])
        stats = summary['stats']
        self.assertEqual(stats['events'], 1, stats)
        self.assertEqual(stats['received'], 1, stats)
        self.assertEqual(stats['clients'], 1, stats)

    def test_notices_strong_typing(self):
        codes = [1, 2, 3, 99]
        script = []
        for code in codes:
            script += [('send', [('notice', code)]), ('wait', 0.05)]
        oracle = oracle_run(script)
        session, rec_path = self._serve_default([], 'notices.jsonl', 1.0)
        client = drive_script(session.port, script, rec_path, checkpoints=None)
        self.assertIsNotNone(client)
        time.sleep(0.05)
        client.close()
        summary = self._finish(session, auth='off', inject='record', timeout=8.0)
        notices = summary['notices']
        self.assertEqual([n['code'] for n in notices], codes, notices)
        self.assertEqual([n['kind'] for n in notices], ['screen_off', 'screen_on', 'app_gone', 'other'], notices)
        self.assertEqual([n['message'] for n in notices],
                         [notice_text(1), notice_text(2), notice_text(3), notice_text(99)], notices)
        self.assertEqual([n['message'] for n in oracle['notices']], [n['message'] for n in notices])
        self.assertEqual(read_records(rec_path), [], 'NOTICE records must not inject')
        stats = summary['stats']
        self.assertEqual(stats['notices'], 4, stats)
        self.assertEqual(stats['events'], 4, stats)
        self.assertEqual(stats['received'], 4, stats)
        self.assertEqual(filtered_logs(summary['logs'], [n['message'] for n in notices]),
                         [n['message'] for n in notices], summary['logs'])

    def test_split_records_and_leftover_dropped(self):
        script = [('send', [('down', 1000, 2000)]), ('wait', 0.05),
                  ('send', [('up', 1000, 2000)])]
        oracle = oracle_run(script)
        session, rec_path = self._serve_default([], 'split.jsonl', 1.0)
        c = WireClient(session.port)
        self.addCleanup(c.close)
        down = records_bytes([('down', 1000, 2000)])
        c.send_raw(down[:4])
        time.sleep(0.08)
        self.assertEqual(read_records(rec_path), [], 'partial record must not inject')
        c.send_raw(down[4:])
        wait_records(rec_path, 2)
        up = records_bytes([('up', 1000, 2000)])
        c.send_raw(up[:1])
        time.sleep(0.08)
        self.assertEqual(len(read_records(rec_path)), 2, 'split UP must not inject yet')
        c.send_raw(up[1:])
        got = wait_records(rec_path, 4)
        c.send_raw(records_bytes([('down', 5000, 5000)])[:4])
        time.sleep(0.08)
        self.assertEqual(len(read_records(rec_path)), 4, 'leftover partial record must not inject')
        c.close()
        summary = self._finish(session, auth='off', inject='record', timeout=8.0)
        self.assertEqual(len(read_records(rec_path)), 4,
                         'leftover partial record must be dropped on disconnect')
        compare_records(self, got, oracle['records'], allow_tick=1, context='split')
        stats = summary['stats']
        self.assertEqual(stats['events'], 2, stats)
        self.assertEqual(stats['received'], 2, stats)
        self.assertIn('触摸通道已断开', summary['logs'])

    def test_stop_releases_held_press_promptly(self):
        session = ServeSession(['--auth', 'off', '--inject', 'record', '--record',
                                os.path.join(self.tmp, 'stop.jsonl'), '--desktop', DEFAULT_DESKTOP_STR,
                                '--rect', DEFAULT_RECT_STR, '--duration', '0.8'], timeout=15.0)
        self.addCleanup(session.close)
        t0 = time.monotonic()
        session.start()
        rec_path = os.path.join(self.tmp, 'stop.jsonl')
        c = WireClient(session.port)
        self.addCleanup(c.close)
        c.send_records([('down', 1000, 2000)])
        got = wait_records(rec_path, 2)
        self.assertEqual([r['flags'] for r in got], [FLAG_ABS_MOVE, FLAG_LEFTDOWN])
        summary = self._finish(session, auth='off', inject='record', timeout=6.0)
        elapsed = time.monotonic() - t0
        self.assertLess(elapsed, 2.5, 'stop should be prompt: elapsed=%.2fs' % elapsed)
        self.assertGreaterEqual(elapsed, 0.6, 'duration=0.8 should be honored: elapsed=%.2fs' % elapsed)
        recs = check_record_shape(read_records(rec_path))
        self.assertEqual([r['flags'] for r in recs], [FLAG_ABS_MOVE, FLAG_LEFTDOWN, FLAG_LEFTUP],
                         'stop must release the held press with LEFTUP: %r' % (recs,))
        self.assertIn('触摸手势已被重置（触摸服务已停止）', summary['logs'])
        self.assertIn('触摸通道已断开', summary['logs'])
        closed, leftover = c.expect_closed(timeout=2.0)
        self.assertTrue(closed, 'accepted connection should be closed by stop')
        self.assertEqual(leftover, b'')
        stats = summary['stats']
        self.assertEqual(stats['events'], 1, stats)
        self.assertEqual(stats['received'], 1, stats)

    def test_inject_null_mode(self):
        session, _ = self._serve(['--auth', 'off', '--inject', 'null', '--desktop', DEFAULT_DESKTOP_STR,
                                  '--rect', DEFAULT_RECT_STR, '--duration', '0.7'], record=None)
        c = WireClient(session.port)
        self.addCleanup(c.close)
        c.send_records([('down', 1000, 2000), ('up', 1000, 2000)])
        time.sleep(0.1)
        c.close()
        summary = self._finish(session, auth='off', inject='null', timeout=8.0)
        stats = summary['stats']
        self.assertEqual(stats['events'], 2, stats)
        self.assertEqual(stats['received'], 2, stats)
        self.assertEqual(reset_lines(summary['logs']), [], summary['logs'])


@needs_input
class InputTakeoverTests(ServeTestBase):
    def test_takeover_and_stale_eof(self):
        session, rec_path = self._serve(['--auth', 'off', '--desktop', DEFAULT_DESKTOP_STR,
                                         '--rect', DEFAULT_RECT_STR, '--duration', '1.7'],
                                        record='takeover.jsonl')
        c1 = WireClient(session.port)
        self.addCleanup(c1.close)
        c1.send_records([('down', 1000, 2000)])
        recs = wait_records(rec_path, 2)
        self.assertEqual([r['flags'] for r in recs], [FLAG_ABS_MOVE, FLAG_LEFTDOWN])
        c2 = WireClient(session.port)
        self.addCleanup(c2.close)
        recs = wait_records(rec_path, 3)
        self.assertEqual(recs[2]['flags'], FLAG_LEFTUP,
                         'takeover must release the old held press: %r' % (recs,))
        c2.send_records([('down', 9000, 9000)])
        recs = wait_records(rec_path, 5)
        self.assertEqual([r['flags'] for r in recs],
                         [FLAG_ABS_MOVE, FLAG_LEFTDOWN, FLAG_LEFTUP, FLAG_ABS_MOVE, FLAG_LEFTDOWN])
        c1.close()
        time.sleep(0.35)
        recs = check_record_shape(read_records(rec_path))
        self.assertEqual(len(recs), 5,
                         'stale EOF from the old connection released the new press: %r' % (recs,))
        c2.send_records([('up', 9100, 9000)])
        recs = wait_records(rec_path, 7)
        self.assertEqual([r['flags'] for r in recs],
                         [FLAG_ABS_MOVE, FLAG_LEFTDOWN, FLAG_LEFTUP, FLAG_ABS_MOVE, FLAG_LEFTDOWN,
                          FLAG_ABS_MOVE, FLAG_LEFTUP])
        c2.close()
        summary = self._finish(session, auth='off', inject='record', timeout=8.0)
        logs = summary['logs']
        self.assertEqual(reset_lines(logs), ['触摸手势已被重置（新连接接管）'], logs)
        connects = [i for i, l in enumerate(logs) if l.startswith('触摸通道已连接')]
        self.assertEqual(len(connects), 2, logs)
        between = logs[connects[0] + 1:connects[1] + 1]
        self.assertIn('触摸通道已断开', between,
                      'old connection disconnect must be logged before the new connect line: %r' % (logs,))
        reset_idx = [i for i, l in enumerate(logs) if l.startswith('触摸手势已被重置')]
        self.assertEqual(len(reset_idx), 1, logs)
        self.assertGreater(reset_idx[0], connects[0],
                           'takeover reset should be logged after the first connect line: %r' % (logs,))
        self.assertGreaterEqual(sum(1 for l in logs if l == '触摸通道已断开'), 2, logs)
        stats = summary['stats']
        self.assertEqual(stats['clients'], 2, stats)
        self.assertEqual(stats['events'], 3, stats)
        self.assertEqual(stats['received'], 3, stats)
        self.assertEqual(stats['merged'], 0, stats)
        self.assertEqual(stats['rejected_auth'], 0, stats)


@needs_input
class InputAuthTests(ServeTestBase):
    def _auth_serve(self, auth, extra, record, duration):
        return self._serve(['--auth', auth, '--secret', SECRET_HEX, '--desktop', DEFAULT_DESKTOP_STR,
                            '--rect', DEFAULT_RECT_STR] + list(extra) + ['--duration', str(duration)],
                           record=record)

    def _compat_down_up_flags(self):
        return [FLAG_ABS_MOVE, FLAG_LEFTDOWN, FLAG_ABS_MOVE, FLAG_LEFTUP]

    def test_strict_auth_valid(self):
        secret = secret_bytes()
        session, rec_path = self._auth_serve('strict', ['--double-click-ms', '500'],
                                             'strict_valid.jsonl', 1.2)
        c = WireClient(session.port)
        self.addCleanup(c.close)
        challenge = c.read_exact(9, timeout=3.0)
        self.assertEqual(len(challenge), 9, 'expected 9-byte AUTH challenge, got %r' % (challenge,))
        action, x, y, nonce = REC.unpack(challenge)
        self.assertEqual((action, x, y), (AUTH_ACTION, AUTH_CHALLENGE_X, AUTH_VERSION))
        responses = auth_response_records(auth_proof(secret, nonce))
        c.send_raw(responses[0] + responses[1])
        time.sleep(0.05)
        c.send_raw(responses[2] + responses[3])
        time.sleep(0.1)
        self.assertEqual(read_records(rec_path), [], 'AUTH records must never inject')
        c.send_records([('down', 1000, 2000), ('up', 1000, 2000)])
        got = wait_records(rec_path, 4)
        c.close()
        summary = self._finish(session, auth='strict', inject='record', timeout=8.0)
        self.assertEqual([r['flags'] for r in got],
                         [FLAG_ABS_MOVE, FLAG_LEFTDOWN, FLAG_ABS_MOVE, FLAG_LEFTUP])
        stats = summary['stats']
        self.assertEqual(stats['authenticated_clients'], 1, stats)
        self.assertEqual(stats['legacy_clients'], 0, stats)
        self.assertEqual(stats['rejected_auth'], 0, stats)
        self.assertEqual(stats['received'], 2, 'AUTH records must not reach TouchProcessor: %r' % (stats,))
        self.assertEqual(stats['events'], 2, stats)
        self.assertEqual(stats['clients'], 1, stats)
        logs = summary['logs']
        self.assertEqual([l for l in logs if '认证失败' in l or '旧版手机' in l], [], logs)
        self.assertIn('触摸通道已断开', logs)

    def test_strict_rejects_bad_auth(self):
        secret = secret_bytes()
        session, rec_path = self._auth_serve('strict', ['--auth-fail-threshold', '5'],
                                             'strict_reject.jsonl', 1.4)
        # 1) partial auth then a normal record before authentication completes
        c1 = WireClient(session.port)
        self.addCleanup(c1.close)
        chal1 = c1.read_exact(9, timeout=3.0)
        self.assertEqual(len(chal1), 9)
        proof1 = auth_proof(secret, REC.unpack(chal1)[3])
        res1 = auth_response_records(proof1)
        c1.send_raw(res1[0] + res1[1])
        time.sleep(0.05)
        c1.send_records([('down', 1000, 2000)])
        closed, _ = c1.expect_closed(timeout=2.5)
        self.assertTrue(closed, 'unauthenticated normal record must close the connection')
        # 2) out-of-order AUTH response (index 1 before 0)
        c2 = WireClient(session.port)
        self.addCleanup(c2.close)
        chal2 = c2.read_exact(9, timeout=3.0)
        self.assertEqual(len(chal2), 9)
        proof2 = auth_proof(secret, REC.unpack(chal2)[3])
        res2 = auth_response_records(proof2)
        c2.send_raw(res2[1])
        closed, _ = c2.expect_closed(timeout=2.5)
        self.assertTrue(closed, 'out-of-order AUTH response must close the connection')
        # 3) wrong proof chunk 2
        c3 = WireClient(session.port)
        self.addCleanup(c3.close)
        chal3 = c3.read_exact(9, timeout=3.0)
        self.assertEqual(len(chal3), 9)
        bad_proof = flip_proof(auth_proof(secret, REC.unpack(chal3)[3]), 1)
        c3.send_raw(b''.join(auth_response_records(bad_proof)))
        closed, _ = c3.expect_closed(timeout=2.5)
        self.assertTrue(closed, 'wrong proof must close the connection')
        summary = self._finish(session, auth='strict', inject='record', timeout=8.0)
        self.assertEqual(read_records(rec_path), [], 'rejected clients must never inject')
        stats = summary['stats']
        self.assertEqual(stats['rejected_auth'], 3, stats)
        self.assertEqual(stats['authenticated_clients'], 0, stats)
        self.assertEqual(stats['legacy_clients'], 0, stats)
        self.assertEqual(stats['events'], 0, stats)
        self.assertEqual(stats['received'], 0, stats)
        self.assertEqual(stats['clients'], 3, stats)
        logs = summary['logs']
        fails = [l for l in logs if l.startswith('触摸认证失败:')]
        self.assertEqual(len(fails), 3, logs)
        for line in fails:
            self.assertRegex(line, '^触摸认证失败: 127[.]0[.]0[.]1:[0-9]+$')
        self.assertFalse([l for l in logs if '暂停接受连接' in l], 'threshold 5 not reached: %r' % (logs,))
        self.assertFalse([l for l in logs if '旧版手机' in l], logs)
        self.assertEqual(reset_lines(logs), [], logs)

    def test_strict_rate_limit_and_recovery(self):
        secret = secret_bytes()
        session, rec_path = self._auth_serve(
            'strict', ['--auth-fail-threshold', '2', '--auth-window-ms', '5000',
                       '--auth-cooldown-ms', '700'], 'strict_limit.jsonl', 2.8)
        # two failures reach threshold 2: wrong proof, then old-APK raw DOWN
        c1 = WireClient(session.port)
        self.addCleanup(c1.close)
        chal1 = c1.read_exact(9, timeout=3.0)
        self.assertEqual(len(chal1), 9)
        bad = flip_proof(auth_proof(secret, REC.unpack(chal1)[3]), 3)
        c1.send_raw(b''.join(auth_response_records(bad)))
        closed, _ = c1.expect_closed(timeout=2.5)
        self.assertTrue(closed, 'wrong proof must be rejected')
        c2 = WireClient(session.port)
        self.addCleanup(c2.close)
        c2.send_records([('down', 1000, 2000)])  # old 2.4.9 APK ignores the challenge
        closed, leftover2 = c2.expect_closed(timeout=2.5)
        self.assertTrue(closed, 'old APK unauthenticated DOWN must be rejected')
        self.assertLessEqual(len(leftover2), 9, 'server writes only the challenge: %r' % (leftover2,))
        # during cooldown: closed immediately without a challenge
        c3 = WireClient(session.port)
        self.addCleanup(c3.close)
        closed, leftover3 = c3.expect_closed(timeout=2.5)
        self.assertTrue(closed, 'connection during cooldown must be closed immediately')
        self.assertEqual(leftover3, b'', 'no challenge may be sent during cooldown: %r' % (leftover3,))
        time.sleep(0.9)  # cooldown 700ms expires
        c4 = WireClient(session.port)
        self.addCleanup(c4.close)
        chal4 = c4.read_exact(9, timeout=3.0)
        self.assertEqual(len(chal4), 9, 'after cooldown a fresh challenge must be sent: %r' % (chal4,))
        action, x, y, nonce4 = REC.unpack(chal4)
        self.assertEqual((action, x, y), (AUTH_ACTION, AUTH_CHALLENGE_X, AUTH_VERSION))
        c4.send_raw(b''.join(auth_response_records(auth_proof(secret, nonce4))))
        time.sleep(0.1)
        c4.send_records([('down', 4000, 5000), ('up', 4000, 5000)])
        got = wait_records(rec_path, 4, timeout=4.0)
        c4.close()
        summary = self._finish(session, auth='strict', inject='record', timeout=8.0)
        self.assertEqual([r['flags'] for r in got],
                         [FLAG_ABS_MOVE, FLAG_LEFTDOWN, FLAG_ABS_MOVE, FLAG_LEFTUP])
        stats = summary['stats']
        self.assertEqual(stats['authenticated_clients'], 1, stats)
        self.assertEqual(stats['legacy_clients'], 0, stats)
        self.assertGreaterEqual(stats['rejected_auth'], 2, stats)
        self.assertLessEqual(stats['rejected_auth'], 4, stats)
        self.assertEqual(stats['events'], 2, stats)
        self.assertEqual(stats['received'], 2, stats)
        logs = summary['logs']
        cooldown = [l for l in logs if l == '触摸认证失败次数过多，暂停接受连接 10 秒']
        self.assertEqual(len(cooldown), 1, logs)
        fails = [l for l in logs if l.startswith('触摸认证失败:')]
        self.assertGreaterEqual(len(fails), 2, logs)
        self.assertEqual(reset_lines(logs), [], logs)

    def test_compat_legacy_and_bad_auth(self):
        secret = secret_bytes()
        session, rec_path = self._auth_serve('compat', [], 'compat.jsonl', 1.5)
        # legacy client 1: reads challenge (ignores it), sends touch records
        c1 = WireClient(session.port)
        self.addCleanup(c1.close)
        chal = c1.read_exact(9, timeout=3.0)
        self.assertEqual(len(chal), 9, 'compat mode must still send the challenge')
        action, x, y, _ = REC.unpack(chal)
        self.assertEqual((action, x, y), (AUTH_ACTION, AUTH_CHALLENGE_X, AUTH_VERSION))
        c1.send_records([('down', 4000, 5000), ('up', 4000, 5000)])
        wait_records(rec_path, 4)
        c1.close()
        time.sleep(0.1)
        # legacy client 2: same, must not double count legacy_clients / log
        c2 = WireClient(session.port)
        self.addCleanup(c2.close)
        c2.send_records([('down', 1000, 1000)])
        wait_records(rec_path, 6)
        c2.send_records([('up', 1000, 1000)])
        wait_records(rec_path, 8)
        c2.close()
        time.sleep(0.05)
        # bad AUTH response is still rejected in compat mode
        c3 = WireClient(session.port)
        self.addCleanup(c3.close)
        chal3 = c3.read_exact(9, timeout=3.0)
        self.assertEqual(len(chal3), 9)
        c3.send_raw(REC.pack(AUTH_ACTION, AUTH_RESPONSE_X0 + 1, AUTH_VERSION, 0))
        closed, _ = c3.expect_closed(timeout=2.5)
        self.assertTrue(closed, 'malformed AUTH response must be rejected in compat mode too')
        summary = self._finish(session, auth='compat', inject='record', timeout=8.0)
        got = check_record_shape(read_records(rec_path))
        self.assertEqual([r['flags'] for r in got],
                         self._compat_down_up_flags() + self._compat_down_up_flags())
        stats = summary['stats']
        self.assertEqual(stats['legacy_clients'], 1, 'legacy_clients must count once per server: %r' % (stats,))
        self.assertEqual(stats['authenticated_clients'], 0, stats)
        self.assertEqual(stats['rejected_auth'], 1, stats)
        self.assertEqual(stats['events'], 4, stats)
        self.assertEqual(stats['received'], 4, stats)
        self.assertEqual(stats['clients'], 3, stats)
        logs = summary['logs']
        legacy = [l for l in logs if l.startswith('旧版手机客户端（未认证）已连接:')]
        self.assertEqual(len(legacy), 1, 'legacy log must appear once per server: %r' % (logs,))
        self.assertRegex(legacy[0], '^旧版手机客户端（未认证）已连接: 127[.]0[.]0[.]1:[0-9]+（兼容模式放行）$')
        fails = [l for l in logs if l.startswith('触摸认证失败:')]
        self.assertEqual(len(fails), 1, logs)
        self.assertEqual(reset_lines(logs), [], logs)
        self.assertFalse([l for l in logs if '暂停接受连接' in l], logs)

    def test_auth_off_ignores_auth_records(self):
        session, rec_path = self._serve(['--auth', 'off', '--desktop', DEFAULT_DESKTOP_STR,
                                         '--rect', DEFAULT_RECT_STR, '--duration', '0.9'],
                                        record='authoff.jsonl')
        c = WireClient(session.port)
        self.addCleanup(c.close)
        self.assertEqual(c.read_exact(9, timeout=0.25), b'', 'auth off must not send a challenge')
        c.send_raw(auth_challenge_record(NONCE))
        c.send_raw(b''.join(auth_response_records(bytes.fromhex(PROOF_HEX))))
        c.send_records([('down', 1000, 2000), ('up', 1000, 2000)])
        got = wait_records(rec_path, 4)
        c.close()
        summary = self._finish(session, auth='off', inject='record', timeout=8.0)
        self.assertEqual([r['flags'] for r in got],
                         [FLAG_ABS_MOVE, FLAG_LEFTDOWN, FLAG_ABS_MOVE, FLAG_LEFTUP])
        stats = summary['stats']
        self.assertEqual(stats['received'], 2, 'AUTH records ignored in off mode: %r' % (stats,))
        self.assertEqual(stats['events'], 2, stats)
        self.assertEqual(stats['authenticated_clients'], 0, stats)
        self.assertEqual(stats['legacy_clients'], 0, stats)
        self.assertEqual(stats['rejected_auth'], 0, stats)
        logs = summary['logs']
        self.assertFalse([l for l in logs if '认证失败' in l or '旧版手机' in l], logs)


# ------------------------------------------------------------- record mode
class _POINT(ctypes.Structure):
    _fields_ = [('x', ctypes.c_long), ('y', ctypes.c_long)]


def cursor_pos():
    try:
        user32 = ctypes.windll.user32
    except AttributeError:
        return None
    pt = _POINT()
    if not user32.GetCursorPos(ctypes.byref(pt)):
        return None
    return (int(pt.x), int(pt.y))


@needs_input
class RecordModeTests(ServeTestBase):
    def test_record_mode_never_moves_cursor(self):
        c0 = cursor_pos()
        if c0 is None:
            self.skipTest('GetCursorPos unavailable in this session')
        session, rec_path = self._serve(['--auth', 'off', '--desktop', DEFAULT_DESKTOP_STR,
                                         '--rect', DEFAULT_RECT_STR, '--duration', '1.3'],
                                        record='cursor.jsonl')
        c = WireClient(session.port)
        self.addCleanup(c.close)
        samples = []
        for batch in [[('down', 65535, 65535)], [('move', 0, 0)], [('move', 65535, 0)],
                      [('move', 0, 65535)], [('up', 32768, 32768)]]:
            c.send_records(batch)
            time.sleep(0.03)
            samples.append(cursor_pos())
        c.send_records([('scroll', 0, 80), ('rclick', 60000, 1000)])
        time.sleep(0.1)
        samples.append(cursor_pos())
        c.send_records([('down', 1000, 1000), ('up', 1000, 1000)])
        time.sleep(0.05)
        samples.append(cursor_pos())
        wait_records(rec_path, 16)
        c.close()
        summary = self._finish(session, auth='off', inject='record', timeout=8.0)
        after = cursor_pos()
        # Other processes (or another agent's smoke test) may move the real cursor while
        # this test runs, so absolute equality with the starting point is not a valid
        # oracle.  What record mode must never do is warp the cursor onto one of the
        # scripted injection targets, so check every sample against the mapped screen
        # positions for the scripted (nx, ny) values.
        scripted = [(65535, 65535), (0, 0), (65535, 0), (0, 65535), (32768, 32768),
                    (60000, 1000), (1000, 1000)]
        targets = []
        for nx, ny in scripted:
            pt = old.map_point(DEFAULT_DESKTOP, DEFAULT_DESKTOP, nx, ny)
            targets.append((nx, ny, pt['x'], pt['y']))

        def near_target(sample):
            if sample is None:
                return None
            for nx, ny, tx, ty in targets:
                if abs(sample[0] - tx) <= 2 and abs(sample[1] - ty) <= 2:
                    if c0 is not None and abs(c0[0] - tx) <= 2 and abs(c0[1] - ty) <= 2:
                        continue  # cursor legitimately started on this target
                    return (nx, ny, tx, ty)
            return None

        hit = near_target(after)
        self.assertIsNone(hit, 'record mode moved the real cursor onto scripted target %r: before=%r after=%r'
                          % (hit, c0, after))
        for i, sample in enumerate(samples):
            hit = near_target(sample)
            self.assertIsNone(hit, 'record mode moved the real cursor onto scripted target %r at sample %d: '
                              'before=%r sample=%r' % (hit, i, c0, sample))
        recs = check_record_shape(read_records(rec_path))
        self.assertEqual(len(recs), 16, recs)
        moves = [r for r in recs if r['flags'] == FLAG_ABS_MOVE]
        self.assertTrue(moves)
        self.assertTrue(any(r['dx'] <= 1 for r in moves), 'no left-edge MOVE: %r' % (moves,))
        self.assertTrue(any(r['dx'] >= 65534 for r in moves), 'no right-edge MOVE: %r' % (moves,))
        self.assertTrue(any(r['dy'] <= 1 for r in moves), 'no top-edge MOVE: %r' % (moves,))
        self.assertTrue(any(r['dy'] >= 65534 for r in moves), 'no bottom-edge MOVE: %r' % (moves,))
        self.assertTrue(any(r['flags'] == FLAG_WHEEL and r['data'] == WHEEL_POS for r in recs))
        self.assertEqual([r['flags'] for r in recs if r['flags'] in (FLAG_RIGHTDOWN, FLAG_RIGHTUP)],
                         [FLAG_RIGHTDOWN, FLAG_RIGHTUP])
        logs = summary['logs']
        self.assertFalse([l for l in logs if '吞掉' in l or '拒绝了触摸注入' in l],
                         'record mode must skip SendInput/frozen checks: %r' % (logs,))
        self.assertEqual(reset_lines(logs), [], logs)


if __name__ == '__main__':
    unittest.main()
