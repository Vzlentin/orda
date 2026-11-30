# /// script
# requires-python = ">=3.9"
# dependencies = ["pyte==0.8.2"]
# ///
"""A terminal on a Unix socket, for an agent that drives a program in a terminal.

`serve <sock> <cols> <rows> [--deadline <s>] -- <cmd>` runs a command in a pseudo-terminal, and
`send <sock> [--timeout <s>] <request>` sends one request:

- `keys <text>`: types the keys, with `|` between pauses, and answers `ok`.
- `screen` and `screen plain`: answer the screen, with or without `«»` around coloured cells.
- `resize <cols> <rows>`: answers `ok`.
- `wait <seconds> <text>`: answers `seen` when the text is on the screen, or `timeout`.
- `deadline <seconds>`: moves the deadline of the server to that many seconds from now, and answers `ok`.
- `quit`: stops the program and the server, and answers `ok`.

A SIGTERM or a SIGHUP to `serve` does the same as `quit`.

A known verb with wrong arguments answers `bad <reason>` on the socket, and `send` refuses it
with one line and exit 1 before it connects. `send` writes every answer unchanged. An unknown verb answers `unknown`.

When the program ends, each request answers `ended <code>` and the last screen, and the server
then exits. At the deadline (default 1800 s), the server stops the program, writes `<sock>.end`
and exits, so that a `send` in progress or later says that the time is over. Each answer has
at least one line, so `send` fails when the server closes with no answer.
"""

import argparse
import fcntl
import functools
import math
import os
import pty
import signal
import socket
import struct
import sys
import termios
import threading
import time

import pyte

KEYS = {
    "<enter>": "\r", "<esc>": "\x1b", "<tab>": "\t", "<s-tab>": "\x1b[Z", "<bs>": "\x7f",
    "<up>": "\x1b[A", "<down>": "\x1b[B", "<right>": "\x1b[C", "<left>": "\x1b[D",
    "<c-c>": "\x03", "<c-e>": "\x05", "<c-v>": "\x16", "<space>": " ",
}
DEADLINE = 1800.0
SEND_LIMIT = 10.0
ACCEPT_POLL = 0.2
READ_LIMIT = 5.0
DRAIN = 0.5
GRACE = 1.0
WAIT_POLL = 0.05


class Term:
    """What the threads of the server share."""

    def __init__(self, pid, fd, cols, rows, deadline):
        self.pid = pid
        self.limit = time.monotonic() + deadline
        self.fd = fd
        self.screen = pyte.Screen(cols, rows)
        self.stream = pyte.ByteStream(self.screen)
        self.lock = threading.Lock()
        self.ended = threading.Event()
        self.code = None
        self.quit = threading.Event()
        self.told_end = threading.Event()
        self.over = threading.Event()
        self.active_lock = threading.Lock()
        self.active = 0


class BadRequest(Exception):
    """A request with a known verb and wrong arguments."""


def set_size(fd, cols, rows):
    fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))


def pump(term):
    while True:
        try:
            data = os.read(term.fd, 65536)
        except OSError:
            return
        if not data:
            return
        with term.lock:
            term.stream.feed(data)


def reap(term, pumping):
    _, status = os.waitpid(term.pid, 0)
    term.code = os.waitstatus_to_exitcode(status)
    pumping.join(DRAIN)
    term.ended.set()


def render(screen, marks):
    lines = []
    for y in range(screen.lines):
        row = screen.buffer[y]
        text = ""
        inside = False
        for x in range(screen.columns):
            cell = row[x]
            selected = marks and cell.bg != "default"
            if selected and not inside:
                text += "«"
            if not selected and inside:
                text += "»"
            inside = selected
            text += cell.data or " "
        if inside:
            text += "»"
        lines.append(text.rstrip())
    return "\n".join(lines) + "\n"


def decode_keys(text):
    for name, value in KEYS.items():
        text = text.replace(name, value)
    return text


def ended_answer(term):
    with term.lock:
        return f"ended {term.code}\n" + render(term.screen, False)


def plain_screen(term):
    with term.lock:
        return render(term.screen, False)


def positive_integer(text):
    """The value of an integer above 0 written in ASCII digits, or None."""
    if not (text.isascii() and text.isdecimal()) or int(text) == 0:
        return None
    return int(text)


def finite_seconds(text):
    """The value of a finite number of seconds, 0 or more, or None."""
    try:
        value = float(text)
    except ValueError:
        return None
    if not math.isfinite(value) or value < 0:
        return None
    return value


def parse_request(request):
    """The verb and the checked arguments of a request. An unknown verb has no arguments."""
    verb, _, rest = request.partition(" ")
    if verb == "keys":
        if not rest:
            raise BadRequest("keys needs text")
        return verb, (rest,)
    if verb == "screen":
        if rest not in ("", "plain"):
            raise BadRequest(f"screen takes nothing or plain, not {rest!r}")
        return verb, (rest != "plain",)
    if verb == "resize":
        sizes = [positive_integer(word) for word in rest.split()]
        if len(sizes) != 2 or None in sizes:
            raise BadRequest(f"resize needs two positive integers, not {rest!r}")
        return verb, tuple(sizes)
    if verb == "wait":
        seconds, _, text = rest.partition(" ")
        value = finite_seconds(seconds)
        if value is None:
            raise BadRequest(f"wait needs seconds, not {seconds!r}")
        if not text:
            raise BadRequest("wait needs text")
        return verb, (value, text)
    if verb == "deadline":
        value = finite_seconds(rest)
        if not value:
            raise BadRequest(f"deadline needs a positive number of seconds, not {rest!r}")
        return verb, (value,)
    if verb == "quit":
        if rest:
            raise BadRequest(f"quit takes nothing, not {rest!r}")
        return verb, ()
    return verb, ()


def wait_for(term, seconds, text):
    limit = time.monotonic() + seconds
    while True:
        if term.over.is_set():
            return ""
        if term.ended.is_set():
            return ended_answer(term)
        if text in plain_screen(term):
            return "seen\n"
        if time.monotonic() >= limit:
            return "timeout\n"
        time.sleep(WAIT_POLL)


def handle(request, term):
    if term.over.is_set():
        return ""
    if term.ended.is_set():
        return ended_answer(term)
    try:
        verb, args = parse_request(request)
    except BadRequest as error:
        return f"bad {error}\n"
    if verb == "keys":
        for part in args[0].split("|"):
            if term.over.is_set():
                return ""
            if term.ended.is_set():
                return ended_answer(term)
            try:
                os.write(term.fd, decode_keys(part).encode())
            except OSError:
                pass
            time.sleep(0.15)
        return "ok\n"
    if verb == "screen":
        with term.lock:
            return render(term.screen, args[0])
    if verb == "resize":
        cols, rows = args
        # The screen takes the new size before SIGWINCH, so that pump feeds the redraw to it.
        with term.lock:
            term.screen.resize(rows, cols)
            set_size(term.fd, cols, rows)
        return "ok\n"
    if verb == "wait":
        return wait_for(term, *args)
    if verb == "deadline":
        term.limit = time.monotonic() + args[0]
        return "ok\n"
    if verb == "quit":
        term.quit.set()
        return "ok\n"
    return "unknown\n"


def read_request(conn):
    conn.settimeout(READ_LIMIT)
    chunks = []
    while chunk := conn.recv(65536):
        chunks.append(chunk)
    return b"".join(chunks).decode()


def connection(conn, term):
    try:
        answer = handle(read_request(conn), term)
        conn.sendall(answer.encode())
        if answer.startswith("ended "):
            term.told_end.set()
    except OSError:
        pass
    finally:
        conn.close()
        with term.active_lock:
            term.active -= 1


def kill_group(term, sig):
    try:
        os.killpg(term.pid, sig)
    except OSError:
        pass


def stop(term, reaper):
    """Ends the program and its group, then lets each open connection send its answer."""
    kill_group(term, signal.SIGTERM)
    reaper.join(GRACE)
    if reaper.is_alive():
        kill_group(term, signal.SIGKILL)
        reaper.join(GRACE)
    limit = time.monotonic() + READ_LIMIT + GRACE
    while time.monotonic() < limit:
        with term.active_lock:
            if term.active == 0:
                return
        time.sleep(WAIT_POLL)


def remove(path):
    try:
        os.unlink(path)
    except FileNotFoundError:
        pass


def quit_on(term, signum, frame):
    """The handler of SIGTERM and SIGHUP: stops the program and the server, as `quit` does."""
    term.quit.set()


def start(command, cols, rows, deadline):
    pid, fd = pty.fork()
    if pid == 0:
        os.environ["TERM"] = "xterm-256color"
        try:
            os.execvp(command[0], command)
        except OSError as error:
            sys.stderr.write(f"term: {command[0]}: {error}\n")
        os._exit(127)
    set_size(fd, cols, rows)
    return Term(pid, fd, cols, rows, deadline)


def serve(path, cols, rows, deadline, command):
    marker = path + ".end"
    remove(path)
    remove(marker)
    server = socket.socket(socket.AF_UNIX)
    server.bind(path)
    server.listen()
    server.settimeout(ACCEPT_POLL)
    term = start(command, cols, rows, deadline)
    for signum in (signal.SIGTERM, signal.SIGHUP):
        signal.signal(signum, functools.partial(quit_on, term))
    pumping = threading.Thread(target=pump, args=(term,), daemon=True)
    pumping.start()
    reaper = threading.Thread(target=reap, args=(term, pumping), daemon=True)
    reaper.start()
    while True:
        if term.quit.is_set():
            stop(term, reaper)
            break
        if time.monotonic() >= term.limit:
            with open(marker, "w") as file:
                file.write("deadline\n")
            term.over.set()
            stop(term, reaper)
            break
        with term.active_lock:
            idle = term.active == 0
        if term.told_end.is_set() and idle:
            break
        try:
            conn, _ = server.accept()
        except socket.timeout:
            continue
        with term.active_lock:
            term.active += 1
        threading.Thread(target=connection, args=(conn, term), daemon=True).start()
    server.close()
    remove(path)


def fail(line):
    sys.stderr.write(f"term: {line}\n")
    sys.exit(1)


def gone(path, line):
    """Fails with the line of the deadline when the server passed it, or else with `line`."""
    if os.path.exists(path + ".end"):
        fail(f"the time of the drive is over: the server of {path} passed its deadline")
    fail(line)


def request_limit(verb, args, timeout):
    if timeout is not None:
        return timeout
    if verb == "wait":
        return SEND_LIMIT + args[0]
    return SEND_LIMIT


def send(path, request, timeout):
    try:
        verb, args = parse_request(request)
    except BadRequest as error:
        fail(f"bad request: {error}")
    limit = request_limit(verb, args, timeout)
    end = time.monotonic() + limit
    client = socket.socket(socket.AF_UNIX)
    chunks = []
    try:
        client.settimeout(limit)
        try:
            client.connect(path)
        except (FileNotFoundError, ConnectionRefusedError):
            gone(path, f"no server at {path}")
        client.settimeout(max(end - time.monotonic(), 0.001))
        client.sendall(request.encode())
        client.shutdown(socket.SHUT_WR)
        while True:
            client.settimeout(max(end - time.monotonic(), 0.001))
            chunk = client.recv(65536)
            if not chunk:
                break
            chunks.append(chunk)
    except socket.timeout:
        fail(f"no answer from {path} in {limit:g} s")
    except OSError as error:
        gone(path, f"{path}: {error}")
    finally:
        client.close()
    if not chunks:
        gone(path, f"the server of {path} ended with no answer")
    sys.stdout.write(b"".join(chunks).decode())


def size(text):
    value = positive_integer(text)
    if value is None:
        raise argparse.ArgumentTypeError(f"not a positive integer: {text!r}")
    return value


def seconds(text):
    value = finite_seconds(text)
    if not value:
        raise argparse.ArgumentTypeError(f"not a positive number of seconds: {text!r}")
    return value


def parser():
    top = argparse.ArgumentParser(prog="term.py", description="A terminal on a Unix socket.")
    actions = top.add_subparsers(dest="action", required=True)
    serving = actions.add_parser("serve", help="run a command in a pseudo-terminal")
    serving.add_argument("socket")
    serving.add_argument("cols", type=size)
    serving.add_argument("rows", type=size)
    serving.add_argument("--deadline", type=seconds, default=DEADLINE)
    serving.add_argument("program")
    serving.add_argument("args", nargs=argparse.REMAINDER)
    sending = actions.add_parser("send", help="send one request")
    sending.add_argument("socket")
    sending.add_argument("--timeout", type=seconds)
    sending.add_argument("verb")
    sending.add_argument("words", nargs=argparse.REMAINDER)
    return top


def main(args):
    options = parser().parse_args(args)
    if options.action == "serve":
        command = [options.program, *options.args]
        serve(options.socket, options.cols, options.rows, options.deadline, command)
    else:
        send(options.socket, " ".join([options.verb, *options.words]), options.timeout)


if __name__ == "__main__":
    main(sys.argv[1:])
