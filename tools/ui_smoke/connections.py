"""The TCP connections of an application and of the processes it starts
(session v0.6.1-H), read from the tables of Windows, without any right of
administrator. Used by `own_traffic.py` and `crash_reports.py`.

What it cannot see: a connection opened and closed between two readings
(some ten milliseconds apart, and 50 more for a process that has just
started), the children of a process that lived less than that, UDP, whose
table names no peer, and what a service of Windows does for the application,
the lookup of a name included.
"""

import ctypes
import ctypes.wintypes as wt
import ipaddress
import os
import socket
import struct
import subprocess
import sys
import threading
import time

LISTEN = 2
WEBVIEW = "msedgewebview2.exe"
LONGEST_GAP = 1.0  # seconds without a reading past which seeing nothing proves nothing

kernel = ctypes.WinDLL("kernel32", use_last_error=True)
iphlpapi = ctypes.WinDLL("iphlpapi")


class Entry(ctypes.Structure):
    _fields_ = [
        ("size", wt.DWORD), ("usage", wt.DWORD), ("pid", wt.DWORD), ("heap", ctypes.c_size_t),
        ("module", wt.DWORD), ("threads", wt.DWORD), ("parent", wt.DWORD), ("priority", wt.LONG),
        ("flags", wt.DWORD), ("name", wt.WCHAR * 260),
    ]


kernel.CreateToolhelp32Snapshot.restype = wt.HANDLE
kernel.CreateToolhelp32Snapshot.argtypes = [wt.DWORD, wt.DWORD]
kernel.Process32FirstW.argtypes = kernel.Process32NextW.argtypes = [wt.HANDLE, ctypes.c_void_p]
kernel.CloseHandle.argtypes = [wt.HANDLE]
kernel.OpenProcess.restype = wt.HANDLE
kernel.OpenProcess.argtypes = [wt.DWORD, wt.BOOL, wt.DWORD]
kernel.GetProcessTimes.argtypes = [wt.HANDLE] + [ctypes.POINTER(ctypes.c_uint64)] * 4


def processes():
    """`{pid: (parent, name)}` of the whole machine."""
    snapshot = kernel.CreateToolhelp32Snapshot(2, 0)
    if snapshot in (None, wt.HANDLE(-1).value):
        raise RuntimeError(f"CreateToolhelp32Snapshot: {ctypes.get_last_error()}")
    entry = Entry()
    entry.size = ctypes.sizeof(entry)
    found = {}
    more = kernel.Process32FirstW(snapshot, ctypes.byref(entry))
    while more:
        found[entry.pid] = (entry.parent, entry.name)
        more = kernel.Process32NextW(snapshot, ctypes.byref(entry))
    kernel.CloseHandle(snapshot)
    if not found:
        raise RuntimeError("the list of the processes is empty")
    return found


def started(pid):
    """When the process started, in the unit of Windows; None if it ended or
    may not be asked."""
    handle = kernel.OpenProcess(0x1000, False, pid)  # PROCESS_QUERY_LIMITED_INFORMATION
    if not handle:
        return None
    times = [ctypes.c_uint64() for _ in range(4)]
    known = kernel.GetProcessTimes(handle, *(ctypes.byref(t) for t in times))
    kernel.CloseHandle(handle)
    return times[0].value if known else None


def is_child(pid, parent):
    """Windows keeps the number of a parent that ended, then gives it to
    another program: a child is younger than its parent. In doubt, yes."""
    child, parent = started(pid), started(parent)
    return child is None or parent is None or child >= parent


def connections():
    """`(pid, address, port)` of every TCP connection of the machine, IPv4
    and IPv6, listeners left out."""
    found = []
    for family, form, length in ((socket.AF_INET, "<I4sI4sII", 24), (socket.AF_INET6, "<16sII16sIIII", 56)):
        size = wt.DWORD(0)
        iphlpapi.GetExtendedTcpTable(None, ctypes.byref(size), False, int(family), 5, 0)
        while True:
            size.value += 4096
            table = ctypes.create_string_buffer(size.value)
            status = iphlpapi.GetExtendedTcpTable(table, ctypes.byref(size), False, int(family), 5, 0)
            if status != 122:  # ERROR_INSUFFICIENT_BUFFER: the table grew
                break
        if status:
            raise RuntimeError(f"GetExtendedTcpTable: {status}")
        for i in range(struct.unpack_from("<I", table)[0]):
            row = struct.unpack_from(form, table, 4 + i * length)
            if family == socket.AF_INET:
                state, _, _, remote, port, pid = row
            else:
                _, _, _, remote, _, port, state, pid = row
            if state != LISTEN:
                found.append((pid, socket.inet_ntop(family, remote), socket.ntohs(port & 0xFFFF)))
    return found


def is_outside(address):
    ip = ipaddress.ip_address(address)
    ip = getattr(ip, "ipv4_mapped", None) or ip
    return not (ip.is_loopback or ip.is_unspecified)


class Watch:
    """Reads the connections of the process `root` and of its descendants,
    from another thread, until `stop`."""

    def __init__(self, root):
        self.root = root
        self.tree = {root: "root"}
        self.strangers = set()
        self.seen = {}
        self.readings = 0
        self.gap = 0.0
        self.error = None
        self.start = time.time()
        self.running = True
        self.thread = threading.Thread(target=self._run, daemon=True)
        self.thread.start()

    def _run(self):
        try:
            last = 0.0
            read = time.time()
            while self.running:
                if time.time() - last > 0.05:
                    self._follow(processes())
                    last = time.time()
                for pid, address, port in connections():
                    if pid in self.tree:
                        at = round(time.time() - self.start, 1)
                        self.seen.setdefault((pid, address, port), (self.tree[pid], at))
                self.readings += 1
                self.gap = max(self.gap, time.time() - read)
                read = time.time()
                time.sleep(0.003)
        except Exception as error:  # reported by `outside`, never silent
            self.error = error

    def _follow(self, now):
        """A process leaves the tree when it ends: Windows gives its number
        to another program."""
        self.tree = {pid: name for pid, name in self.tree.items() if pid in now}
        self.strangers &= {(pid, parent) for pid, (parent, _) in now.items()}
        grown = True
        while grown:
            grown = False
            for pid, (parent, name) in now.items():
                if parent not in self.tree or pid in self.tree or (pid, parent) in self.strangers:
                    continue
                if is_child(pid, parent):
                    self.tree[pid] = name
                    grown = True
                else:
                    self.strangers.add((pid, parent))

    def stop(self):
        self.running = False
        self.thread.join(5)
        if self.thread.is_alive():
            self.error = self.error or "the reading did not stop"

    def follows_webview(self):
        """Whether WebView2 is among the processes read: if not, seeing no
        connection proves nothing."""
        return WEBVIEW in [name.lower() for name in self.tree.values()]

    def outside(self):
        """`(name, address, port, seconds)` of the connections that left the
        machine."""
        if self.error or not self.readings:
            raise RuntimeError(f"the connections were not read: {self.error}")
        if self.gap > LONGEST_GAP:
            raise RuntimeError(f"the connections were not read for {self.gap:.1f} s: run again on a quieter machine")
        return [
            (name, address, port, at)
            for (_, address, port), (name, at) in self.seen.items()
            if is_outside(address)
        ]


def sees_a_short_connection():
    """Whether `Watch` sees what it should: a grandchild of this script that
    holds a connection to 127.0.0.1 for 50 ms."""
    with socket.create_server(("127.0.0.1", 0)) as server:
        port = server.getsockname()[1]
        inner = f"import socket,time;time.sleep(0.5);s=socket.create_connection(('127.0.0.1',{port}));time.sleep(0.05);s.close()"
        outer = f"import subprocess,sys;subprocess.run([sys.executable,'-c',{inner!r}])"
        child = subprocess.Popen([sys.executable, "-c", outer])
        watch = Watch(child.pid)
        child.wait(20)
        watch.stop()
        return any(p == port for _, _, p in watch.seen)


if __name__ == "__main__":
    sys.exit("used by own_traffic.py and crash_reports.py" if os.name == "nt" else "Windows only")
