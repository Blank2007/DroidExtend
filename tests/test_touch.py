"""Behaviour tests for the touch channel that do not need a phone.

CI can only prove what runs headless, so these cover the parts of the channel
that are pure logic: the wire format is read as documented, a burst of positions
collapses to its newest one, a disconnect lets go of a held button (the bug that
otherwise leaves Windows sitting in a drag loop), scroll deltas keep their sign,
and the double-click snap only fires on a real second tap.

The one piece that actually talks to Windows -- touch.Injector -- is replaced
with a recording fake, so nothing here moves the mouse or needs a desktop.
"""
import os
import socket
import sys
import threading
import time
import unittest

_ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
_HOST = os.path.join(_ROOT, "host")
if _HOST not in sys.path:
    sys.path.insert(0, _HOST)

import touch  # noqa: E402  (after the path fix above)


def _pack(action, x, y, z):
    """Pack then unpack, so every test also pins the 9-byte wire format down."""
    return touch.REC.unpack(touch.REC.pack(action, x, y, z))


class FakeInjector(object):
    """Records what would have been injected, and keeps a button state."""

    def __init__(self):
        self.calls = []
        self.down_flag = False
        self.released_with = None

    def down(self, x, y):
        self.calls.append(("down", x, y))
        self.down_flag = True

    def move(self, x, y):
        self.calls.append(("move", x, y))

    def up(self, x, y):
        self.calls.append(("up", x, y))
        self.down_flag = False

    def right_click(self, x, y):
        self.calls.append(("right", x, y))

    def scroll(self, dx, dy):
        self.calls.append(("scroll", dx, dy))

    def release(self, why=""):
        self.released_with = why
        if not self.down_flag:
            return False
        self.down_flag = False
        self.calls.append(("release", why))
        return True

    def held_for(self):
        return 0.0

    def set_rect(self, rect):
        self.rect = rect

    def set_device(self, device):
        self.device = device


class TouchTests(unittest.TestCase):

    def make(self, notices=None):
        logs = []
        fake = FakeInjector()
        collect = (lambda code, msg: notices.append((code, msg))) if notices is not None else None
        srv = touch.TouchServer(log=logs.append, injector=fake, on_notice=collect)
        return srv, fake, logs

    # ------------------------------------------------------------- the batch
    def test_a_burst_of_positions_collapses_to_the_newest_one(self):
        srv, fake, _ = self.make()
        srv._apply_all([
            _pack(touch.MOVE, 1, 1, 0),
            _pack(touch.MOVE, 2, 2, 0),
            _pack(touch.MOVE, 3, 3, 0),
        ])
        self.assertEqual(fake.calls, [("move", 3, 3)])
        self.assertEqual(srv.stats["merged"], 2)
        self.assertEqual(srv.stats["received"], 3)

    def test_events_keep_their_order(self):
        srv, fake, _ = self.make()
        srv._apply_all([
            _pack(touch.DOWN, 10, 20, 0),
            _pack(touch.MOVE, 11, 21, 0),
            _pack(touch.MOVE, 12, 22, 0),
            _pack(touch.UP, 13, 23, 0),
        ])
        self.assertEqual(fake.calls, [
            ("down", 10, 20),
            ("move", 12, 22),
            ("up", 13, 23),
        ])

    def test_positions_that_are_not_next_to_each_other_stay_separate(self):
        srv, fake, _ = self.make()
        srv._apply_all([
            _pack(touch.DOWN, 1, 1, 0),
            _pack(touch.MOVE, 2, 2, 0),
            _pack(touch.UP, 3, 3, 0),
            _pack(touch.MOVE, 4, 4, 0),
        ])
        self.assertEqual(srv.stats["merged"], 0)
        self.assertEqual([c[0] for c in fake.calls], ["down", "move", "up", "move"])

    # ------------------------------------------------------- the wire format
    def test_scroll_keeps_its_signs(self):
        srv, fake, _ = self.make()
        dx, dy = -120, 240
        z = (dx & 0xFFFF) | ((dy & 0xFFFF) << 16)
        srv._apply_all([_pack(touch.SCROLL, 0, 0, z)])
        self.assertEqual(fake.calls, [("scroll", -120, 240)])

    def test_right_click_reaches_the_injector(self):
        srv, fake, _ = self.make()
        srv._apply_all([_pack(touch.RCLICK, 600, 700, 0)])
        self.assertEqual(fake.calls, [("right", 600, 700)])

    def test_notice_is_reported_once(self):
        notices = []
        srv, fake, logs = self.make(notices)
        srv._apply_all([_pack(touch.NOTICE, touch.SCREEN_OFF, 0, 0)])
        self.assertEqual(srv.stats["notices"], 1)
        self.assertEqual(len(notices), 1)
        self.assertEqual(notices[0][0], touch.SCREEN_OFF)
        self.assertEqual(fake.calls, [])
        self.assertIn(touch.NOTICE_TEXT[touch.SCREEN_OFF], logs)

    # ---------------------------------------------------------- double clicks
    def test_second_tap_snaps_onto_the_first(self):
        srv, fake, _ = self.make()
        srv._apply_all([
            _pack(touch.DOWN, 1000, 1000, 0),
            _pack(touch.UP, 1000, 1000, 0),
            _pack(touch.DOWN, 1100, 1100, 0),
            _pack(touch.UP, 1100, 1100, 0),
        ])
        self.assertEqual(fake.calls, [
            ("down", 1000, 1000),
            ("up", 1000, 1000),
            ("down", 1000, 1000),   # snapped onto the first tap
            ("up", 1000, 1000),
        ])
        self.assertEqual(srv.stats["double"], 1)

    def test_a_drag_is_not_half_of_a_double_click(self):
        srv, fake, _ = self.make()
        srv._apply_all([
            _pack(touch.DOWN, 1000, 1000, 0),
            _pack(touch.MOVE, 1500, 1500, 0),
            _pack(touch.UP, 1500, 1500, 0),
            _pack(touch.DOWN, 1000, 1000, 0),
        ])
        self.assertEqual(fake.calls[-1], ("down", 1000, 1000))
        self.assertEqual(srv.stats["double"], 0)

    def test_release_forgets_the_click(self):
        srv, fake, _ = self.make()
        srv._apply_all([
            _pack(touch.DOWN, 1000, 1000, 0),
            _pack(touch.UP, 1000, 1000, 0),
        ])
        srv.release("test")
        self.assertIsNone(srv._last_click)
        srv._apply_all([_pack(touch.DOWN, 1000, 1000, 0)])
        self.assertEqual(srv.stats["double"], 0)

    # ------------------------------------------------------------ disconnect
    def test_disconnect_lets_go_of_a_held_button(self):
        srv, fake, logs = self.make()
        listener = socket.socket()
        listener.bind(("127.0.0.1", 0))
        listener.listen(1)
        phone = socket.create_connection(listener.getsockname(), timeout=3)
        conn, _ = listener.accept()
        listener.close()
        reader = threading.Thread(target=srv._read, args=(conn,))
        reader.daemon = True
        reader.start()
        phone.sendall(touch.REC.pack(touch.DOWN, 100, 200, 0))
        deadline = time.time() + 3
        while not fake.calls and time.time() < deadline:
            time.sleep(0.02)
        self.assertEqual(fake.calls, [("down", 100, 200)])
        self.assertTrue(fake.down_flag)

        phone.close()                      # the phone goes away mid-gesture
        reader.join(5)
        self.assertFalse(reader.is_alive())
        self.assertFalse(fake.down_flag, "the button must not stay down")
        self.assertEqual(fake.released_with, "手机断开")
        self.assertTrue(any("断开" in line for line in logs))

    def test_a_second_gesture_after_reconnect_starts_clean(self):
        srv, fake, _ = self.make()
        srv._apply_all([
            _pack(touch.DOWN, 100, 100, 0),
            _pack(touch.MOVE, 200, 200, 0),
        ])
        self.assertEqual(srv._press, "moved")
        srv.release("手机断开")
        self.assertIsNone(srv._press)
        srv._apply_all([_pack(touch.DOWN, 100, 100, 0)])
        self.assertEqual(fake.calls[-1], ("down", 100, 100))


if __name__ == "__main__":
    unittest.main()
