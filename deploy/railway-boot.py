# Railway boot loader for Kestrel. Built from GitHub (deploy/Dockerfile.railway), it starts the
# program in the image. Without that (no GitHub link, no registry):
# Runs on the public python:3.13-slim image. If /data/bin/kestrel-runner matches KESTREL_SHA256
# it execs it. Otherwise it accepts one upload (PUT /upload) whose SHA-256 must equal
# KESTREL_SHA256 — only the exact program the operator pinned can be installed, so no
# upload password is needed. If KESTREL_UPLOAD_TOKEN is set, X-Upload-Token must match too.
import hashlib, hmac, http.server, os, shutil, sys

DATA = os.environ.get("KESTREL_DATA", "/data")
BIN = os.path.join(DATA, "bin", "kestrel-runner")
WANT = os.environ.get("KESTREL_SHA256", "").strip().lower()
TOKEN = os.environ.get("KESTREL_UPLOAD_TOKEN", "")
PORT = int(os.environ.get("PORT", "7171"))
MAX = 64 * 1024 * 1024


def digest(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


HOME = os.path.join(DATA, "home")  # the owner's persistent home folder (Terminal, npm, pip)
TOOLS = os.path.join(DATA, "tools")
APT_CACHE = os.path.join(DATA, "apt", "archives")
APT_LIST = os.path.join(HOME, ".kestrel", "apt-packages")
# Always there: the browser for Ghost-Tabs and the basics a terminal needs.
BASE_APT = ["chromium", "xvfb", "fonts-liberation", "fonts-dejavu-core", "fonts-noto-core", "fonts-noto-cjk", "fonts-noto-color-emoji", "git", "curl", "ca-certificates",
            "procps", "less", "nano", "unzip", "xz-utils", "openssh-client", "build-essential"]
NODE_MAJOR = "22"

BASHRC = r"""# Kestrel server terminal. This folder (/data/home) survives restarts and updates.
export PATH="$HOME/.npm-global/bin:$HOME/.local/bin:/data/tools/node/bin:$PATH"
export NPM_CONFIG_PREFIX="$HOME/.npm-global" PIP_USER=1 PIP_BREAK_SYSTEM_PACKAGES=1
PS1='\[\e[38;5;202m\]kestrel\[\e[0m\] \w \$ '
# System packages live outside /data, so Kestrel remembers what you install with apt
# and reinstalls it (from a local cache) every time the server starts.
apt() {
  command apt "$@"; local rc=$?
  if [ $rc -eq 0 ] && [ "$1" = install ]; then
    shift; for p in "$@"; do case "$p" in -*) ;; *) grep -qxF "$p" ~/.kestrel/apt-packages 2>/dev/null || echo "$p" >> ~/.kestrel/apt-packages;; esac; done
  fi
  return $rc
}
apt-get() { apt "$@"; }
"""


def sh(args, log):
    import subprocess
    with open(log, "a") as f:
        return subprocess.call(args, stdout=f, stderr=f, env={**os.environ, "DEBIAN_FRONTEND": "noninteractive"})


def setup_machine():
    """A persistent server computer: home folder, Node + npm, git, the browser, and
    every apt package the owner installed before. Failures are logged, never fatal."""
    os.makedirs(os.path.join(HOME, ".kestrel"), exist_ok=True)
    os.makedirs(os.path.join(APT_CACHE, "partial"), exist_ok=True)
    rc = os.path.join(HOME, ".bashrc")
    if not os.path.exists(rc) or "Kestrel server terminal" not in open(rc).read():
        with open(rc, "w") as f:
            f.write(BASHRC)
    prof = os.path.join(HOME, ".profile")
    if not os.path.exists(prof):
        with open(prof, "w") as f:
            f.write('[ -f ~/.bashrc ] && . ~/.bashrc\n')
    want = list(BASE_APT)
    if os.path.exists(APT_LIST):
        want += [l.strip() for l in open(APT_LIST) if l.strip() and not l.startswith("#")]
    log = "/tmp/kestrel-apt.log"
    opt = ["-o", f"Dir::Cache::Archives={APT_CACHE}"]
    print(f"kestrel boot: preparing the server computer ({len(want)} packages, cached on /data)", flush=True)
    if sh(["apt-get", "-qq", *opt, "update"], log) != 0 or sh(
        ["apt-get", "-qq", "-y", *opt, "install", "--no-install-recommends", *want], log
    ) != 0:
        # One bad package name shouldn't take the rest down: install them one by one.
        for p in want:
            if sh(["apt-get", "-qq", "-y", *opt, "install", "--no-install-recommends", p], log) != 0:
                print(f"kestrel boot: couldn't install {p} (see {log})", flush=True)
    node = os.path.join(TOOLS, "node", "bin", "node")
    if not os.path.exists(node):
        try:
            install_node()
        except Exception as e:  # noqa: BLE001
            print(f"kestrel boot: Node.js install failed: {e}", flush=True)
    os.environ["HOME"] = HOME
    os.environ["PATH"] = ":".join([os.path.join(HOME, ".npm-global", "bin"), os.path.join(HOME, ".local", "bin"),
                                   os.path.join(TOOLS, "node", "bin"), os.environ.get("PATH", "/usr/bin:/bin")])
    os.environ["NPM_CONFIG_PREFIX"] = os.path.join(HOME, ".npm-global")
    os.environ["PIP_USER"] = "1"
    os.environ["PIP_BREAK_SYSTEM_PACKAGES"] = "1"
    os.environ.setdefault("SHELL", "/bin/bash")
    have = [t for t in ("chromium", "node", "npm", "git", "curl", "gcc") if shutil.which(t)]
    print("kestrel boot: ready — " + ", ".join(have), flush=True)


def install_node():
    """Official Node.js LTS tarball, checked against nodejs.org's SHA-256 list."""
    import io, tarfile, urllib.request
    base = f"https://nodejs.org/dist/latest-v{NODE_MAJOR}.x/"
    sums = urllib.request.urlopen(base + "SHASUMS256.txt", timeout=60).read().decode()
    line = next(l for l in sums.splitlines() if l.endswith("-linux-x64.tar.xz"))
    want, name = line.split()
    blob = urllib.request.urlopen(base + name, timeout=300).read()
    if hashlib.sha256(blob).hexdigest() != want:
        raise RuntimeError("checksum mismatch")
    tmp = os.path.join(TOOLS, "node.part")
    shutil.rmtree(tmp, ignore_errors=True)
    os.makedirs(tmp)
    with tarfile.open(fileobj=io.BytesIO(blob), mode="r:xz") as t:
        t.extractall(tmp, filter="tar")
    inner = os.path.join(tmp, name[: -len(".tar.xz")])
    shutil.rmtree(os.path.join(TOOLS, "node"), ignore_errors=True)
    os.replace(inner, os.path.join(TOOLS, "node"))
    shutil.rmtree(tmp, ignore_errors=True)
    print(f"kestrel boot: installed {name[:-7]}", flush=True)


def run():
    setup_machine()
    print(f"kestrel boot: starting {BIN}", flush=True)
    os.execv(BIN, [BIN, "--serve", f"0.0.0.0:{PORT}", "--data", DATA])


# Built from GitHub (deploy/Dockerfile.railway): the program is in the image, no upload.
BUILT = os.environ.get("KESTREL_BUILT_BIN", "")
if BUILT and os.path.exists(BUILT):
    BIN = BUILT
    run()

if len(WANT) != 64:
    sys.exit("kestrel boot: KESTREL_SHA256 must be set to the program's SHA-256")
if os.path.exists(BIN) and digest(BIN) == WANT:
    run()

done = False


class Upload(http.server.BaseHTTPRequestHandler):
    def reply(self, code, text):
        body = (text + "\n").encode()
        self.send_response(code)
        self.send_header("Content-Type", "text/plain")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        self.reply(503, "Kestrel is being installed. Try again in a minute.")

    def do_PUT(self):
        global done
        if self.path != "/upload" or (TOKEN and not hmac.compare_digest(self.headers.get("X-Upload-Token", ""), TOKEN)):
            return self.reply(403, "forbidden")
        size = int(self.headers.get("Content-Length", "0"))
        if not 0 < size <= MAX:
            return self.reply(413, "bad size")
        os.makedirs(os.path.dirname(BIN), exist_ok=True)
        tmp = BIN + ".part"
        h = hashlib.sha256()
        with open(tmp, "wb") as f:
            left = size
            while left:
                chunk = self.rfile.read(min(left, 1 << 20))
                if not chunk:
                    break
                left -= len(chunk)
                h.update(chunk)
                f.write(chunk)
        if h.hexdigest() != WANT:
            os.remove(tmp)
            return self.reply(400, "sha256 mismatch")
        os.chmod(tmp, 0o755)
        os.replace(tmp, BIN)
        done = True
        self.reply(200, "installed")


srv = http.server.HTTPServer(("0.0.0.0", PORT), Upload)
print("kestrel boot: waiting for the program upload", flush=True)
while not done:
    srv.handle_request()
srv.server_close()
run()
