"""Tests of the watch of the connections (`tools/ui_smoke/connections.py`)."""

import os
import socket
import subprocess
import sys
import time
import unittest
from unittest import mock

if os.name != "nt":
    raise unittest.SkipTest("reads the tables of Windows")

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "ui_smoke"))
import connections  # noqa: E402

SLEEPER = [sys.executable, "-c", "import time; time.sleep(30)"]


class ConnectionsTest(unittest.TestCase):
    def test_a_connection_of_50_ms_by_a_grandchild_is_seen(self):
        self.assertTrue(connections.sees_a_short_connection())

    def test_a_list_of_processes_that_fails_is_an_error_not_a_silence(self):
        for failure in (
            mock.patch.object(connections.kernel, "CreateToolhelp32Snapshot", return_value=connections.wt.HANDLE(-1).value),
            mock.patch.object(connections.kernel, "Process32FirstW", return_value=0),
        ):
            watch = connections.Watch(os.getpid())
            time.sleep(0.2)
            with failure:
                time.sleep(0.3)
            watch.stop()
            with self.assertRaises(RuntimeError):
                watch.outside()

    def test_a_blocked_reading_is_an_error(self):
        read = connections.connections
        for seconds, limit in ((1.5, 5), (3, 0.1)):  # a gap, then a thread that does not end
            calls = []

            def slow():
                calls.append(1)
                if len(calls) == 2:
                    time.sleep(seconds)
                return read()

            with mock.patch.object(connections, "connections", slow):
                watch = connections.Watch(os.getpid())
                time.sleep(0.5)
                join = watch.thread.join
                with mock.patch.object(watch.thread, "join", lambda _: join(limit)):
                    watch.stop()
                with self.assertRaises(RuntimeError):
                    watch.outside()
                join(5)

    def test_a_child_is_followed_whatever_its_name(self):
        child = subprocess.Popen(["ping", "-n", "30", "127.0.0.1"], stdout=subprocess.DEVNULL)
        try:
            watch = connections.Watch(os.getpid())
            time.sleep(0.5)
            watch.stop()
            self.assertEqual(watch.tree.get(child.pid, "").lower(), "ping.exe")
            self.assertFalse(watch.follows_webview())
        finally:
            child.kill()
            child.wait()

    def test_a_process_older_than_its_parent_is_a_stranger(self):
        child = subprocess.Popen(SLEEPER)
        try:
            self.assertTrue(connections.is_child(child.pid, os.getpid()))
            self.assertFalse(connections.is_child(os.getpid(), child.pid))
        finally:
            child.kill()
            child.wait()

    def test_the_name_of_a_process_that_ended_is_kept(self):
        with socket.create_server(("127.0.0.1", 0)) as server:
            port = server.getsockname()[1]
            code = f"import socket,time;time.sleep(0.5);s=socket.create_connection(('127.0.0.1',{port}));time.sleep(0.2)"
            child = subprocess.Popen([sys.executable, "-c", code])
            watch = connections.Watch(os.getpid())
            child.wait(20)
            time.sleep(0.3)
            watch.stop()
        with mock.patch.object(connections, "is_outside", return_value=True):
            names = [name for name, _, p, _ in watch.outside() if p == port]
        self.assertNotIn(child.pid, watch.tree)
        self.assertTrue(names and all(name.lower().startswith("python") for name in names), names)


if __name__ == "__main__":
    unittest.main()
