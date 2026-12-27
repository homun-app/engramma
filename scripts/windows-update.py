# The parts of windows-update.sh that Git Bash cannot do.
import http.server
import json
import os
import subprocess
import sys
import time
import urllib.parse
import zipfile

what, args = sys.argv[1], sys.argv[2:]


def touch(path):
    open(path, "w").close()


def until_there(path):
    while not os.path.exists(path):
        time.sleep(0.2)


if what == "zip":  # <archive> <program>...
    with zipfile.ZipFile(args[0], "w", zipfile.ZIP_DEFLATED) as out:
        for path in args[1:]:
            out.write(path, os.path.basename(path))

elif what == "serve":  # <folder> <version> <file for the port>
    folder, version, told = args

    class Release(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            path = urllib.parse.urlparse(self.path).path
            if path == "/repos/homun-app/engramma/releases":
                name = "engramma-cli-installer.ps1"
                url = f"http://127.0.0.1:{self.server.server_port}/{name}"
                asset = {"name": name, "browser_download_url": url}
                release = {"tag_name": f"v{version}", "prerelease": True}
                body = json.dumps([{**release, "assets": [asset]}]).encode()
            else:
                file = os.path.join(folder, os.path.basename(path))
                if not os.path.isfile(file):
                    self.send_error(404)
                    return
                with open(file, "rb") as f:
                    body = f.read()
            self.send_response(200)
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            if path.endswith(".zip") and os.path.exists(os.path.join(folder, "slow")):
                # half of it, and then a line that says nothing
                self.wfile.write(body[: len(body) // 2])
                self.wfile.flush()
                touch(os.path.join(folder, "half"))
                time.sleep(120)
                return
            self.wfile.write(body)

    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Release)
    server.daemon_threads = True
    with open(told + ".new", "w") as f:
        f.write(str(server.server_port))
    os.replace(told + ".new", told)
    server.serve_forever()

elif what == "mcp":  # <mcp.json> <file that says it answers> <file that ends it>
    # as Cursor would: from the entry `connect` wrote
    with open(args[0], encoding="utf-8") as f:
        entry = json.load(f)["mcpServers"]["engramma"]
    client = subprocess.Popen(
        [entry["command"], *entry["args"]],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
    )

    def say(said):
        client.stdin.write((json.dumps({"jsonrpc": "2.0", **said}) + "\n").encode())
        client.stdin.flush()

    def ask(n, method, params):
        say({"id": n, "method": method, "params": params})
        while True:
            line = client.stdout.readline()
            assert line, "Engramma ended"
            answer = json.loads(line)
            if answer.get("id") == n:
                assert "result" in answer, answer
                return json.dumps(answer["result"])

    def finds(n):
        said = {"name": "memory_search", "arguments": {"query": "boiler"}}
        found = ask(n, "tools/call", said)
        assert "serviced in March" in found, found

    about = {"name": "update", "version": "1"}
    hello = {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": about}
    ask(1, "initialize", hello)
    say({"method": "notifications/initialized"})
    finds(2)
    touch(args[1])
    until_there(args[2])
    # the program it was started from has been replaced: it goes on
    finds(3)
    client.stdin.close()
    client.wait(20)
    print("the assistant's Engramma found the note after the update too")

elif what == "hold":  # <file> <file that says it is open> <file that ends it>
    with open(args[0], "rb"):
        touch(args[1])
        until_there(args[2])

else:
    sys.exit(f"unknown: {what}")
