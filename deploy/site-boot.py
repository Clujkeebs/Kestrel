# Serves the kestrel.sh homepage (apps/web/dist) on a host with no GitHub link.
# Runs on the public python:3.13-slim image. The site is a .tar.gz whose SHA-256 must equal
# SITE_SHA256: if /data/site-<sha>.tar.gz is there it's served, otherwise the first
# PUT /upload with exactly that file installs it. Nothing else can be uploaded.
import hashlib, http.server, io, os, shutil, sys, tarfile

DATA = os.environ.get("SITE_DATA", "/data")
WANT = os.environ.get("SITE_SHA256", "").strip().lower()
PORT = int(os.environ.get("PORT", "8080"))
ROOT = os.path.join(DATA, "site")
ARCHIVE = os.path.join(DATA, f"site-{WANT}.tar.gz")
MAX = 32 * 1024 * 1024

if len(WANT) != 64:
    sys.exit("site boot: SITE_SHA256 must be set")


def install(blob: bytes) -> None:
    tmp = ROOT + ".part"
    shutil.rmtree(tmp, ignore_errors=True)
    os.makedirs(tmp)
    with tarfile.open(fileobj=io.BytesIO(blob), mode="r:gz") as t:
        t.extractall(tmp, filter="data")
    shutil.rmtree(ROOT, ignore_errors=True)
    os.replace(tmp, ROOT)


if os.path.exists(ARCHIVE) and hashlib.sha256(open(ARCHIVE, "rb").read()).hexdigest() == WANT:
    if not os.path.isdir(ROOT):
        install(open(ARCHIVE, "rb").read())


class Site(http.server.SimpleHTTPRequestHandler):
    def __init__(self, *a, **k):
        super().__init__(*a, directory=ROOT, **k)

    def end_headers(self):
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("Referrer-Policy", "strict-origin-when-cross-origin")
        if self.path.startswith("/assets/"):
            self.send_header("Cache-Control", "public, max-age=31536000, immutable")
        super().end_headers()

    def send_error(self, code, message=None, explain=None):
        page = os.path.join(ROOT, "404.html")
        if code == 404 and os.path.exists(page):
            body = open(page, "rb").read()
            self.send_response(404)
            self.send_header("Content-Type", "text/html; charset=utf-8")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        super().send_error(code, message, explain)

    def do_GET(self):
        if not os.path.isdir(ROOT):
            body = b"Kestrel's site is being installed. Try again in a minute.\n"
            self.send_response(503)
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        super().do_GET()

    def do_PUT(self):
        size = int(self.headers.get("Content-Length", "0"))
        if self.path != "/upload" or not 0 < size <= MAX:
            self.send_response(403)
            self.end_headers()
            return
        blob = self.rfile.read(size)
        if hashlib.sha256(blob).hexdigest() != WANT:
            self.send_response(400)
            self.end_headers()
            self.wfile.write(b"sha256 mismatch\n")
            return
        with open(ARCHIVE + ".part", "wb") as f:
            f.write(blob)
        os.replace(ARCHIVE + ".part", ARCHIVE)
        install(blob)
        self.send_response(200)
        self.end_headers()
        self.wfile.write(b"installed\n")

    def log_message(self, fmt, *args):
        pass


print(f"site boot: serving on {PORT} ({'ready' if os.path.isdir(ROOT) else 'waiting for upload'})", flush=True)
http.server.ThreadingHTTPServer(("0.0.0.0", PORT), Site).serve_forever()
