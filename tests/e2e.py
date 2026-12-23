"""Ende-zu-Ende-Tests gegen echtes Claude Code. Verbraucht wenige Haiku-Tokens.

Nutzt eigene Settings und Pipes, ~/.claude/settings.json bleibt unberührt.
Aufruf: python tests/e2e.py [szenario ...]
"""
import glob, json, os, queue, re, shutil, subprocess, sys, tempfile, threading, time, uuid
from concurrent.futures import ThreadPoolExecutor

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
EXE = os.path.join(ROOT, "target", "debug", "agent-status.exe")
CLAUDE = sorted(glob.glob(os.path.expanduser(
    "~/.vscode/extensions/anthropic.claude-code-*/resources/native-binary/claude.exe")), key=os.path.getmtime)[-1]
LIMIT = 55
TOUCH = "Run exactly this with the Bash tool and nothing else: touch {} && echo done. If it is refused, do not retry, just say so."


class Run:
    def __init__(self, name, broker=True, mode="default"):
        self.end = time.time() + LIMIT
        self.dir = tempfile.mkdtemp(prefix=f"agent-status-{name}-")
        self.env = {k: v for k, v in os.environ.items() if not k.startswith("CLAUDE")}
        self.env["AGENT_STATUS_PIPE"] = f"agent-status-e2e-{uuid.uuid4().hex}"
        self.broker = None
        if broker:
            self.broker = subprocess.Popen([EXE, "serve"], env=self.env, stdout=subprocess.DEVNULL)
        settings = {"hooks": {"PermissionRequest": [{"hooks": [
            {"type": "command", "command": EXE.replace("\\", "/"), "args": ["hook"], "timeout": 86400}]}]}}
        self.claude = subprocess.Popen(
            [CLAUDE, "--output-format", "stream-json", "--verbose", "--input-format", "stream-json",
             "--permission-prompt-tool=stdio", "--setting-sources=", "--settings", json.dumps(settings),
             "--model", "haiku", "--permission-mode", mode],
            cwd=self.dir, env=self.env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
            text=True, encoding="utf-8")
        self.rows = queue.Queue()
        threading.Thread(target=self._read, daemon=True).start()
        self.send({"type": "control_request", "request_id": "init", "request": {"subtype": "initialize"}})

    def _read(self):
        for line in self.claude.stdout:
            self.rows.put(json.loads(line))

    def send(self, row):
        self.claude.stdin.write(json.dumps(row) + "\n")
        self.claude.stdin.flush()

    def prompt(self, text):
        self.send({"type": "user", "message": {"role": "user", "content": text}})

    def until(self, kind):
        while True:
            row = self.rows.get(timeout=max(0.1, self.end - time.time()))
            if row["type"] == kind:
                return row

    def cli(self, *args):
        return subprocess.run([EXE, *args], env=self.env, capture_output=True, text=True, encoding="utf-8")

    def pending(self, want=True):
        while time.time() < self.end:
            out = self.cli("pending").stdout
            if bool(out) == want:
                return out
            time.sleep(0.1)
        raise TimeoutError(f"pending != {want}: {out}")

    def decide(self, action, *args):
        request = re.match(r"#(\d+)", self.pending()).group(1)
        done = self.cli(action, request, *args)
        assert done.returncode == 0, done.stderr

    def host_allow(self, row):
        self.send({"type": "control_response", "response": {"subtype": "success", "request_id": row["request_id"],
                   "response": {"behavior": "allow", "updatedInput": row["request"]["input"]}}})

    def has(self, file):
        return os.path.exists(os.path.join(self.dir, file))

    def close(self):
        for process in (self.claude, self.broker):
            if process:
                process.kill()
                process.wait()
        self.clean()

    def clean(self):
        """Entfernt nur, was dieser Lauf erzeugt hat. Der Ordnername ist zufällig und eindeutig."""
        unique = os.path.basename(self.dir)
        home = os.path.expanduser("~/.claude")
        # Claude ersetzt im Projektnamen alles außer Buchstaben und Ziffern durch "-".
        slug = re.sub(r"[^A-Za-z0-9]", "-", unique)
        for path in glob.glob(os.path.join(home, "projects", f"*{slug}")) + [self.dir]:
            shutil.rmtree(path, ignore_errors=True)
        for path in glob.glob(os.path.join(home, "plans", "*.md")):
            with open(path, encoding="utf-8") as file:
                ours = unique in file.read()
            if ours:
                os.remove(path)


def allow(r):
    r.prompt(TOUCH.format("a.txt"))
    r.decide("allow")
    r.until("control_cancel_request")  # der Dialog in VS Code schließt sich
    r.until("result")
    assert r.has("a.txt")


def always(r):
    r.prompt(TOUCH.format("a.txt"))
    r.decide("allow", "0")
    r.until("result")
    assert r.has("a.txt")
    with open(os.path.join(r.dir, ".claude", "settings.local.json"), encoding="utf-8") as file:
        assert "touch a.txt" in file.read()


def deny(r):
    r.prompt(TOUCH.format("a.txt") + " Quote the refusal reason word for word.")
    r.decide("deny", "Grund", "Zebra77")
    assert "Zebra77" in r.until("result")["result"]
    assert not r.has("a.txt")


def question(r):
    r.prompt("Call AskUserQuestion once with two questions: 'Which color?' with options Red and Blue, and "
             "'Which fruits?' with options Apple, Pear, Plum and multiSelect true. Then repeat my answers.")
    r.decide("answer", "Türkis", "Apple, Plum")
    result = r.until("result")["result"]
    assert all(word in result for word in ("Türkis", "Apple", "Plum")), result


def plan(r):
    r.prompt("Plan only this: create a file p.txt containing hi. Do not explore. Write the plan file, then call "
             "ExitPlanMode at once. After approval create the file with the Write tool.")
    for _ in range(4):
        out = r.pending()
        r.decide("allow")
        if "ExitPlanMode" in out:
            break
    else:
        raise AssertionError("ExitPlanMode kam nicht an")
    while not r.has("p.txt"):  # nach der Freigabe darf Claude schreiben, fragt aber evtl. erneut
        if r.cli("pending").stdout:
            r.decide("allow")
        assert time.time() < r.end, "Plan wurde nicht umgesetzt"
        time.sleep(0.2)


def plan_deny(r):
    r.prompt("Plan only this: create a file p.txt containing hi. Do not explore. Write the plan file, then call "
             "ExitPlanMode at once. If the plan is rejected, quote the reason word for word and stop.")
    assert "ExitPlanMode" in r.pending()
    r.decide("deny", "Grund", "Zebra77")
    assert "Zebra77" in r.until("result")["result"]
    assert not r.has("p.txt")


def agents(r):
    r.prompt("Start two general-purpose subagents with the Agent tool in one message, both with run_in_background "
             "true. Each runs exactly one Bash command and stops: the first `touch one.txt`, the second `touch two.txt`. "
             "Then end your turn.")
    while r.pending().count("touch") < 4:  # je Anfrage eine Kopfzeile und eine Regel
        time.sleep(0.1)
    first, second = re.findall(r"^#(\d+)", r.pending(), re.M)
    assert r.cli("allow", first).returncode == 0
    time.sleep(3)
    assert re.findall(r"^#(\d+)", r.pending(), re.M) == [second], "zweite Anfrage ging verloren"
    assert r.cli("allow", second).returncode == 0
    while not (r.has("one.txt") and r.has("two.txt")):
        assert time.time() < r.end
        time.sleep(0.1)


def host_first(r):
    r.prompt(TOUCH.format("a.txt"))
    row = r.until("control_request")
    r.pending()
    r.host_allow(row)
    start = time.time()
    r.pending(want=False)
    assert time.time() - start < 4, "Anfrage blieb stehen"
    r.until("result")
    assert r.has("a.txt")


def no_broker(r):
    r.prompt(TOUCH.format("a.txt"))
    r.host_allow(r.until("control_request"))
    r.until("result")
    assert r.has("a.txt")


def broker_dies(r):
    r.prompt(TOUCH.format("a.txt"))
    row = r.until("control_request")
    r.pending()
    r.broker.kill()
    time.sleep(1)
    assert not r.has("a.txt"), "ohne Entscheidung ausgeführt"
    r.host_allow(row)
    r.until("result")
    assert r.has("a.txt")


SCENARIOS = {"allow": allow, "always": always, "deny": deny, "question": question, "plan": plan,
             "plan_deny": plan_deny, "agents": agents,
             "host_first": host_first, "no_broker": no_broker, "broker_dies": broker_dies}


def execute(name):
    start, run = time.time(), None
    try:
        run = Run(name, broker=name != "no_broker", mode="plan" if name.startswith("plan") else "default")
        SCENARIOS[name](run)
        error = None
    except Exception as problem:
        error = f"{type(problem).__name__}: {problem}"
    finally:
        if run:
            run.close()
    print(f"{'ok  ' if not error else 'FAIL'} {name:<12} {time.time() - start:5.1f}s {error or ''}", flush=True)
    return not error


if __name__ == "__main__":
    names = sys.argv[1:] or list(SCENARIOS)
    with ThreadPoolExecutor(4) as pool:
        sys.exit(0 if all(list(pool.map(execute, names))) else 1)
