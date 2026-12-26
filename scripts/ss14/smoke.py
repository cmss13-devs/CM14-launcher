"""Exercise the packaged connector against an anonymous loopback fixture."""
import argparse
import http.server
import json
import pathlib
import subprocess
import threading
import uuid


def smoke(path):
    policy = {"identifier": str(uuid.uuid4()), "version": "2", "link": "https://example.org/privacy"}
    hits = []

    class Handler(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            hits.append((self.path, self.headers.get("Authorization")))
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.end_headers()
            self.wfile.write(json.dumps({"auth": {"mode": "Required"}, "privacy_policy": policy}).encode())

    with http.server.HTTPServer(("127.0.0.1", 0), Handler) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        request = {
            "address": f"ss14://127.0.0.1:{server.server_port}/",
            "accepted": dict(policy, version="1"),
        }
        result = subprocess.run([path], input=json.dumps(request), text=True, capture_output=True, timeout=45)
        assert hits == [("/info", None)], (hits, result)
        assert json.loads(result.stdout) == {"state": "policy", "policy": policy}, result
        assert result.returncode == 0, result
        server.shutdown()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executable", type=pathlib.Path)
    smoke(parser.parse_args().executable.resolve())
