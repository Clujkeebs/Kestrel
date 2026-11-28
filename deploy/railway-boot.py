# Railway boot loader for Kestrel, for hosts with no GitHub link and no image registry.
# Runs on the public python:3.13-slim image. If /data/bin/kestrel-runner matches KESTREL_SHA256
# it execs it. Otherwise it accepts one authenticated upload (PUT /upload with header
# X-Upload-Token: $KESTREL_UPLOAD_TOKEN), checks the SHA-256, saves it and execs it.
import hashlib, hmac, http.server, os, sys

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


def run():
    print(f"kestrel boot: starting {BIN}", flush=True)
    os.execv(BIN, [BIN, "--serve", f"0.0.0.0:{PORT}", "--data", DATA])


if len(WANT) != 64:
    sys.exit("kestrel boot: KESTREL_SHA256 must be set to the program's SHA-256")
if os.path.exists(BIN) and digest(BIN) == WANT:
    run()
if len(TOKEN) < 32:
    sys.exit("kestrel boot: program missing; set KESTREL_UPLOAD_TOKEN (32+ chars) to accept an upload")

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
        if self.path != "/upload" or not hmac.compare_digest(self.headers.get("X-Upload-Token", ""), TOKEN):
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
