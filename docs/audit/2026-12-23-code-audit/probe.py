#!/usr/bin/env python3
"""Repros for docs/audit/2026-12-23-code-audit.md: the real binary in a private tmux server.

Usage: probe.py [name ...] (no name: all). Build first with `cargo build --release`, or set WEDI to
another binary. Needs tmux; `metadata` needs macOS. Fixtures go to a fresh temp directory it prints
and never deletes. Never touches the system clipboard.
"""
import os, subprocess, sys, tempfile, time

REPO = os.path.abspath(os.path.join(os.path.dirname(__file__), "../../.."))
BIN = os.environ.get("WEDI", REPO + "/target/release/wedi")
SOCK = "wedi-audit"
DIR = tempfile.mkdtemp(prefix="wedi-audit-")


def tm(*a):
    return subprocess.run(["tmux", "-L", SOCK, "-f", "/dev/null", *a], capture_output=True, text=True).stdout


class Wedi:
    def __init__(self, *args, w=80, h=24, cwd=DIR):
        tm("kill-server")
        time.sleep(0.2)
        cmd = " ".join("'%s'" % a for a in (BIN, *args)) + "; echo EXITED; sleep 1000"
        tm("new-session", "-d", "-x", str(w), "-y", str(h), "-c", cwd, cmd)
        time.sleep(1.2)

    def keys(self, *k, wait=0.35):
        tm("send-keys", *k)
        time.sleep(wait)
        return self

    def lit(self, s, wait=0.35):
        tm("send-keys", "-l", s)
        time.sleep(wait)
        return self

    def screen(self):
        return tm("capture-pane", "-p").rstrip("\n").split("\n")

    def cur(self):
        return tm("display", "-p", "#{cursor_x},#{cursor_y}").strip()

    def status(self):
        return self.screen()[-1]


def f(name, data):
    p = os.path.join(DIR, name)
    with open(p, "wb") as h:
        h.write(data)
    return p


def rd(p):
    with open(p, "rb") as h:
        return h.read()


def title(t):
    print("\n==", t)


def undo_cap():
    title("undo_cap: 1100 words, 1000 undos, is the rest still [modified]?")
    p = f("u.txt", b"")
    w = Wedi(p)
    for _ in range(11):
        w.lit("a " * 100, wait=0.8)
    print("typed :", w.status()[:60])
    for _ in range(11):
        w.keys(*["C-z"] * 100, wait=1.0)
    s = w.screen()
    print("undone:", s[-1][:60], "| first row:", repr(s[0][:40]))
    w.keys("C-q")
    print("one Ctrl+Q ->", "EXITED" if any("EXITED" in l for l in w.screen()) else "still open", "| file:", rd(p)[:20])


def tall_line():
    title("tall_line: one 4000-char line on 80x24, End, type XYZ")
    p = f("tall.txt", b"".join(b"%04d " % i for i in range(800)) + b"\nnext\n")
    w = Wedi(p)
    w.keys("End")
    s = w.screen()
    print("top row   :", s[0][:30], "\nlast text :", s[-2][:40], "\ncursor    :", w.cur())
    w.lit("XYZ")
    s = w.screen()
    print("XYZ on screen:", any("XYZ" in l for l in s))
    w.keys("C-s")
    print("XYZ in file  :", b"XYZ\nnext" in rd(p))
    w.keys("C-o").keys("End")
    print("in Ctrl+O single-line mode, XYZ on screen:", any("XYZ" in l for l in w.screen()))
    w.keys("C-o")
    w.keys("C-Home")
    for _ in range(60):
        w.keys("Down", wait=0.03)
    time.sleep(0.3)
    print("after 60xDown top:", w.screen()[0][:30], w.cur())


def utf16():
    title("utf16: -f utf-16le on BOM-less UTF-16LE ASCII")
    raw = "hello\nworld\n".encode("utf-16-le")
    p = f("u16.txt", raw)
    w = Wedi("-f", "utf-16le", p)
    print("row 1:", repr(w.screen()[0][:30]))
    w.keys("C-s")
    print("after a save, unchanged:", rd(p) == raw, "size", len(raw), "->", len(rd(p)))
    p = f("t16.txt", b"")
    w = Wedi("-t", "utf-16le", p)
    w.lit("hi")
    w.keys("C-s").keys("C-q")
    print("saved by wedi:", rd(p))
    w = Wedi(p)
    print("reopened by wedi:", repr(w.screen()[0][:20]))
    p = f("gb.txt", "中文\n".encode("utf-8"))
    w = Wedi("-f", "gbk", p)
    print("-f gbk on UTF-8 shows:", repr(w.screen()[0][:12]), end=" ")
    w.keys("C-s")
    print("saved as:", rd(p), "utf8 was:", "中文\n".encode())


def stale_selection():
    title("stale_selection: select line 1, go to line 5, type Z")
    p = f("sel.txt", b"".join(b"line %d\n" % i for i in range(1, 9)))
    w = Wedi(p)
    w.keys("S-End").keys("C-g").lit("5").keys("Enter")
    print("cursor after goto:", w.cur())
    w.lit("Z").keys("C-s")
    print("goto:", rd(p)[:45])
    p = f("sel2.txt", b"".join(b"line %d\n" % i for i in range(1, 9)))
    w = Wedi(p)
    w.keys("S-End").keys("C-f").lit("line 6").keys("Enter").lit("Z").keys("C-s")
    print("find:", rd(p)[:45])


def reload_state():
    title("reload_state: search mode + selection survive Ctrl+E reload")
    p = f("r.txt", b"".join(b"foo %d\n" % i for i in range(1, 41)))
    w = Wedi(p)
    w.keys("C-f").lit("foo").keys("Enter")
    f("r.txt", b"short\n")
    w.keys("C-e").lit("utf-8").keys("Enter")
    print("after reload:", w.status()[:70])
    w.keys("C-p")
    s = w.screen()
    print("Ctrl+P:", s[0][:20], "|", s[-1][:70], "| cursor", w.cur())
    w.lit("Q")
    s = w.screen()
    print("type Q:", s[0][:20], s[1][:20], "|", s[-1][:60])
    w.keys("C-s")
    print("file:", rd(p), "| process:", "EXITED/crash" if any("EXITED" in l for l in w.screen()) else "alive")


def formfeed():
    title("formfeed: FF / U+2028 count as line breaks")
    p = f("ff.txt", b"one\x0ctwo\nthree\n")
    w = Wedi(p)
    print("rows:", [l[:12] for l in w.screen()[:4]])
    w.keys("End").lit("XY")
    print("End + XY rows:", [l[:12] for l in w.screen()[:4]], "cursor", w.cur())
    w.keys("C-s")
    print("file:", rd(p))
    p = f("ff2.txt", b"one\x0ctwo\nthree\n")
    w = Wedi(p)
    w.keys("S-Down").keys("S-Down").keys("M-c").keys("C-End").keys("M-v").keys("C-s")
    print("copy 'one FF two LF', paste at end:", rd(p))


def metadata():
    title("metadata: group, xattr, ACL after save; read-only directory")
    p = f("m.txt", b"a\n")
    groups = [g for g in os.getgroups() if g != os.stat(p).st_gid]
    os.chown(p, -1, groups[0])
    subprocess.run(["xattr", "-w", "com.example.tag", "v", p])
    subprocess.run(["chmod", "+a", "everyone allow read", p])
    show = lambda: (os.stat(p).st_gid, subprocess.run(["xattr", p], capture_output=True, text=True).stdout.split(),
                    subprocess.run(["ls", "-le", p], capture_output=True, text=True).stdout.count("allow"))
    print("before (gid, xattrs, acl):", show())
    w = Wedi(p)
    w.lit("x").keys("C-s")
    print(w.status()[:80].strip())
    print("after                    :", show())
    subprocess.run(["chmod", "-N", p])
    d = os.path.join(DIR, "ro")
    os.mkdir(d)
    q = os.path.join(d, "w.txt")
    open(q, "w").write("a\n")
    os.chmod(d, 0o555)
    w = Wedi(q)
    w.lit("x").keys("C-s")
    print("writable file, read-only dir:", w.status()[:120].strip())
    os.chmod(d, 0o755)


def prompt_ctrl():
    title("prompt_ctrl: Ctrl+letters inside a prompt")
    p = f("pc.txt", b"abc\n")
    w = Wedi(p)
    w.keys("C-f").keys("C-v").keys("C-a").keys("C-c")
    print("prompt row:", repr(w.screen()[-2][:40]))


def empty_copy():
    title("empty_copy: Alt+S then Alt+C with nothing selected, after copying a line")
    p = f("ec.txt", b"abc\ndef\n")
    w = Wedi(p)
    w.keys("M-c").keys("M-s").keys("M-c").keys("M-v")
    print(w.status()[:80].strip(), "| rows:", [l[:8] for l in w.screen()[:4]])


def big():
    title("big: 100k-line .rs, Ctrl+End and keystrokes")
    line = b'    let x%d = foo("bar", %d); // comment\n'
    p = f("big.rs", b"".join(line % (i, i) for i in range(100000)))

    def until(w, pred):
        t = time.time()
        while time.time() - t < 60:
            if pred(w.screen()):
                return time.time() - t
            time.sleep(0.02)
        return None

    w = Wedi(p)
    tm("send-keys", "C-End")
    print("Ctrl+End: %.2fs" % until(w, lambda s: any("99999" in l for l in s[:-1])))
    tm("send-keys", "-l", "QQ")
    print("type at end: %.2fs" % until(w, lambda s: any("QQ" in l for l in s)))
    tm("send-keys", "C-Home")
    until(w, lambda s: "x0 " in s[0])
    tm("send-keys", "-l", "WW")
    print("type at top: %.2fs" % until(w, lambda s: "WW" in s[0]))
    tm("send-keys", "C-End")
    print("Ctrl+End after an edit at top: %.2fs" % until(w, lambda s: any("QQ" in l for l in s[:-1])))


ALL = [undo_cap, tall_line, utf16, stale_selection, reload_state, formfeed, metadata, prompt_ctrl, empty_copy, big]
pick = sys.argv[1:]
print("fixtures:", DIR, "binary:", BIN)
for fn in ALL:
    if not pick or fn.__name__ in pick:
        try:
            fn()
        except Exception as e:
            print("PROBE ERROR", fn.__name__, repr(e))
tm("kill-server")
