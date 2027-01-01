"""Passes the files of Forge on to Gradle, for the builds on GitHub.

    python tools/forge.py &
    ./gradlew assemble -Pforge_maven=http://127.0.0.1:8123

The server of Forge now and then does not find a file that it has. Cloudflare repeats that answer for 8 hours and
Gradle for a day. From here Gradle gets an error instead, which nobody remembers, so its next try asks again.
"""
import http.server
import time
import urllib.error
import urllib.request

SERVER = "https://maven.minecraftforge.net"


class Files(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        # Cloudflare does not know an address with a new ending yet.
        request = urllib.request.Request(f"{SERVER}{self.path}?{time.time_ns()}", method=self.command,
                                         headers={"User-Agent": "generic-client"})
        try:
            with urllib.request.urlopen(request, timeout=25) as answer:
                code, size, content = 200, answer.headers["Content-Length"], answer.read()
        except urllib.error.HTTPError as e:
            code, size, content = e.code, None, b""
        except OSError:
            code, size, content = 503, None, b""
        # Gradle only asks for a jar after it has found its description here.
        if code == 404 and self.path.endswith(".jar"):
            code = 503
        self.send_response(code)
        self.send_header("Content-Length", size or str(len(content)))
        self.end_headers()
        self.wfile.write(content)

    do_HEAD = do_GET

    def log_request(self, code="-", size="-"):
        if code == 503:
            super().log_request(code, size)


class Server(http.server.ThreadingHTTPServer):
    # Gradle opens many connections at once, and the usual 5 waiting ones are not enough.
    request_queue_size = 100


if __name__ == "__main__":
    Server(("127.0.0.1", 8123), Files).serve_forever()
