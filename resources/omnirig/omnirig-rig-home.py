import argparse, html, json, subprocess, threading, webbrowser
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import urlparse

parser = argparse.ArgumentParser()
parser.add_argument("--config", required=True)
parser.add_argument("--port", required=True, type=int)
parser.add_argument("--host", default="0.0.0.0")
args = parser.parse_args()
config_path = Path(args.config)
config = json.loads(config_path.read_text(encoding="utf-8-sig"))

def page():
    name = html.escape(config["name"])
    description = html.escape(config.get("description", ""))
    files = "".join(f"<li><code>{html.escape(str(item))}</code></li>" for item in config.get("files", []))
    return f'''<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{name}</title><style>
*{{box-sizing:border-box}}body{{margin:0;min-height:100vh;background:radial-gradient(circle at top,#17304d,#07111f 52%);color:#e9f7ff;font:15px Segoe UI,system-ui,sans-serif;display:grid;place-items:center}}main{{width:min(680px,calc(100% - 32px));padding:28px;border:1px solid #294965;border-radius:22px;background:#0a1828ee;box-shadow:0 24px 70px #0007}}h1{{margin:0 0 8px;font-size:30px}}p{{color:#abc4d5;line-height:1.55}}button{{width:100%;min-height:50px;border:0;border-radius:13px;background:linear-gradient(135deg,#63dff1,#78efb5);color:#06131c;font-weight:800;font-size:16px;cursor:pointer}}button:disabled{{opacity:.55}}#status{{min-height:24px;color:#8ee8c3}}section{{margin-top:22px;padding-top:18px;border-top:1px solid #233e55}}h2{{font-size:13px;text-transform:uppercase;letter-spacing:.1em;color:#86deed}}ul{{padding-left:20px;color:#a9c4d5}}code{{word-break:break-all}}</style></head><body><main><h1>{name}</h1><p>{description}</p><button id="open">Open {name}</button><p id="status">Ready</p><section><h2>Managed programs and files</h2><ul>{files}</ul></section></main><script>
const b=document.getElementById('open'),s=document.getElementById('status');b.onclick=async()=>{{b.disabled=true;s.textContent='Opening…';try{{const r=await fetch('/launch',{{method:'POST'}}),j=await r.json();if(!r.ok)throw Error(j.error||'Could not open');s.textContent=j.message}}catch(e){{s.textContent=e.message}}finally{{b.disabled=false}}}};
</script></body></html>'''.encode()

class Handler(BaseHTTPRequestHandler):
    def log_message(self, *_): pass
    def send(self, status, body, content_type):
        self.send_response(status); self.send_header("Content-Type", content_type); self.send_header("Content-Length", str(len(body))); self.end_headers(); self.wfile.write(body)
    def do_GET(self):
        if urlparse(self.path).path == "/health": return self.send(200, b'{"ready":true}', "application/json")
        self.send(200, page(), "text/html; charset=utf-8")
    def do_POST(self):
        if urlparse(self.path).path != "/launch": return self.send(404, b'{}', "application/json")
        try:
            command = config["launch"]
            subprocess.Popen(command, cwd=config.get("working_directory") or str(config_path.parent), creationflags=0x00000008)
            body = json.dumps({"message": f'{config["name"]} opened.'}).encode()
            self.send(200, body, "application/json")
        except Exception as error:
            self.send(500, json.dumps({"error": str(error)}).encode(), "application/json")

server = ThreadingHTTPServer((args.host, args.port), Handler)
threading.Timer(0.6, lambda: webbrowser.open(f"http://127.0.0.1:{args.port}")).start()
server.serve_forever()
