import io
import json
import os
import threading
import time
import traceback
import uuid
import webbrowser
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from email.parser import BytesParser
from email.policy import default
from pathlib import Path

ROOT = Path(os.environ.get("LOCALAPPDATA", Path.home())) / "HyperBridge" / "OmniRig" / "Flux-2-Klein-4B"
os.environ.setdefault("HF_HOME", str(ROOT / "models"))
OUTPUTS = Path.home() / "Pictures" / "Flux 2 Klein (4B)"
UPLOADS = ROOT / "uploads"
OUTPUTS.mkdir(parents=True, exist_ok=True)
UPLOADS.mkdir(parents=True, exist_ok=True)

lock = threading.Lock()
stop_event = threading.Event()
state = {"status": "ready", "message": "Ready", "step": 0, "total": 4, "image": "", "error": ""}
pipeline = None

HTML = r'''<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Flux 2 Klein (4B)</title><style>
*{box-sizing:border-box}body{margin:0;background:radial-gradient(circle at top,#18314b,#07111f 52%);color:#edf9ff;font:15px system-ui,sans-serif}main{max-width:1100px;margin:auto;padding:24px}header{display:flex;align-items:end;justify-content:space-between;margin-bottom:18px}h1{margin:0;font-size:28px}header p{margin:5px 0;color:#9db6ca}.grid{display:grid;grid-template-columns:minmax(320px,420px) 1fr;gap:18px}.card{background:#0b1929eb;border:1px solid #294961;border-radius:18px;padding:18px;box-shadow:0 18px 55px #0006}label{display:block;color:#8de6f1;font-size:12px;font-weight:800;letter-spacing:.08em;text-transform:uppercase;margin:0 0 8px}textarea,select,input{width:100%;border:1px solid #365973;border-radius:11px;background:#06111d;color:white;padding:12px;font:15px inherit}textarea{height:150px;resize:vertical}.row{display:flex;gap:10px;margin-top:12px}.row>*{flex:1}button{border:0;border-radius:11px;min-height:45px;padding:0 16px;background:linear-gradient(135deg,#5edcf0,#72efb1);color:#06131c;font-weight:850;font-size:15px}button.secondary{background:#152d42;color:#d9f8ff;border:1px solid #365973}button.stop{background:#3a2029;color:#ffc1c9;border:1px solid #793947}button:disabled{opacity:.45}.source{margin-top:12px;color:#a9c0d0}.source img{display:block;width:100%;max-height:180px;object-fit:contain;border-radius:10px;margin-top:8px;background:#050c13}.track{height:13px;border-radius:20px;background:#172c3e;overflow:hidden;margin-top:17px}.bar{height:100%;width:0;background:linear-gradient(90deg,#55d8ec,#75efb2);transition:width .3s}.status{color:#b8cfde;min-height:24px}.result{display:flex;align-items:center;justify-content:center;min-height:570px}.result img{max-width:100%;max-height:70vh;border-radius:13px}.empty{color:#718da3;text-align:center}.download{color:#85eaf3}@media(max-width:780px){.grid{grid-template-columns:1fr}.result{min-height:300px}}</style></head><body><main><header><div><h1>Flux 2 Klein (4B)</h1><p>Local GPU image generation and reference-image editing.</p></div><span>Apache 2.0</span></header><div class="grid"><section class="card"><label for="prompt">Prompt</label><textarea id="prompt" placeholder="Describe the image or how to edit the reference..."></textarea><div class="row"><div><label for="size">Size</label><select id="size"><option>768</option><option selected>1024</option><option>1280</option></select></div><div><label for="seed">Seed</label><input id="seed" type="number" placeholder="Random"></div></div><div class="row"><input id="file" type="file" accept="image/png,image/jpeg,image/webp"><button id="clear" class="secondary">Clear photo</button></div><div id="source" class="source"></div><div class="row"><button id="generate">Generate</button><button id="stop" class="stop" disabled>Stop</button></div><div class="track"><div id="bar" class="bar"></div></div><p id="status" class="status">Ready</p></section><section class="card result" id="result"><div class="empty">Your generated picture will appear here.</div></section></div></main><script>
const $=id=>document.getElementById(id),file=$('file');let running=false;
function selected(){if(!file.files[0]){$('source').innerHTML='';return}const u=URL.createObjectURL(file.files[0]);$('source').innerHTML='<b>Reference image</b><img src="'+u+'">'}file.onchange=selected;$('clear').onclick=()=>{file.value='';selected()};
async function poll(){try{const s=await(await fetch('/api/status?x='+Date.now(),{cache:'no-store'})).json();$('status').textContent=s.message||s.status;$('bar').style.width=(s.total?Math.min(100,(s.step/s.total)*100):0)+'%';running=['loading','generating','stopping'].includes(s.status);$('generate').disabled=running;$('stop').disabled=!running;if(s.image){$('result').innerHTML='<div><img src="/output/'+encodeURIComponent(s.image)+'?x='+Date.now()+'"><p><a class="download" href="/output/'+encodeURIComponent(s.image)+'" download>Download picture</a></p></div>'}if(running)setTimeout(poll,700)}catch(e){$('status').textContent='Connection lost. Retrying...';setTimeout(poll,1500)}}
$('generate').onclick=async()=>{const prompt=$('prompt').value.trim();if(!prompt)return;$('result').innerHTML='<div class="empty">Preparing Flux...</div>';let form=new FormData();form.append('prompt',prompt);form.append('size',$('size').value);form.append('seed',$('seed').value);if(file.files[0])form.append('image',file.files[0]);const r=await fetch('/api/generate',{method:'POST',body:form});if(!r.ok){$('status').textContent=await r.text();return}running=true;poll()};
$('stop').onclick=async()=>{await fetch('/api/stop',{method:'POST'});poll()};poll();</script></body></html>'''


def update(**values):
    with lock:
        state.update(values)


def load_pipeline():
    global pipeline
    if pipeline is not None:
        return pipeline
    update(status="loading", message="Loading Flux 2 Klein onto the GPU...", step=0, total=4)
    import torch
    from diffusers import Flux2KleinPipeline
    pipeline = Flux2KleinPipeline.from_pretrained(
        "black-forest-labs/FLUX.2-klein-4B", torch_dtype=torch.bfloat16,
    )
    pipeline.enable_model_cpu_offload()
    return pipeline


def generate(prompt, size, seed, source):
    try:
        stop_event.clear()
        pipe = load_pipeline()
        if stop_event.is_set():
            update(status="ready", message="Stopped", step=0)
            return
        import torch
        args = dict(prompt=prompt, height=size, width=size, guidance_scale=1.0,
                    num_inference_steps=4, generator=torch.Generator(device="cuda").manual_seed(seed))
        if source:
            from diffusers.utils import load_image
            args["image"] = load_image(str(source))

        def progress(p, step, timestep, callback_kwargs):
            update(status="generating", message=f"Generating - step {step + 1} of 4", step=step + 1, total=4)
            if stop_event.is_set():
                p._interrupt = True
            return callback_kwargs

        update(status="generating", message="Generating - step 1 of 4", step=0, total=4, image="", error="")
        image = pipe(**args, callback_on_step_end=progress).images[0]
        if stop_event.is_set():
            update(status="ready", message="Generation stopped", step=0)
            return
        name = time.strftime("Flux-%Y%m%d-%H%M%S") + f"-{uuid.uuid4().hex[:6]}.png"
        image.save(OUTPUTS / name)
        update(status="complete", message="Complete - saved in Pictures / Flux 2 Klein (4B)", step=4, image=name)
    except Exception as exc:
        traceback.print_exc()
        update(status="error", message=f"Generation failed: {exc}", error=str(exc), step=0)


class Handler(BaseHTTPRequestHandler):
    def send_bytes(self, data, content_type="text/html; charset=utf-8", status=200):
        self.send_response(status); self.send_header("Content-Type", content_type); self.send_header("Content-Length", str(len(data))); self.send_header("Cache-Control", "no-store"); self.end_headers(); self.wfile.write(data)

    def do_GET(self):
        if self.path == "/" or self.path.startswith("/?"):
            return self.send_bytes(HTML.encode())
        if self.path.startswith("/api/status"):
            with lock: data = json.dumps(state).encode()
            return self.send_bytes(data, "application/json")
        if self.path.startswith("/output/"):
            name = self.path.split("/output/", 1)[1].split("?", 1)[0]
            from urllib.parse import unquote
            target = OUTPUTS / Path(unquote(name)).name
            if target.is_file(): return self.send_bytes(target.read_bytes(), "image/png")
        self.send_error(404)

    def do_POST(self):
        if self.path == "/api/stop":
            stop_event.set(); update(status="stopping", message="Stopping after the current GPU step...")
            return self.send_bytes(b'{"ok":true}', "application/json")
        if self.path != "/api/generate": return self.send_error(404)
        with lock:
            if state["status"] in ("loading", "generating", "stopping"):
                return self.send_bytes(b"A generation is already running.", "text/plain", 409)
        length = int(self.headers.get("Content-Length", "0"))
        if length <= 0 or length > 25 * 1024 * 1024:
            return self.send_bytes(b"The request or reference image is too large.", "text/plain", 413)
        envelope = (f"Content-Type: {self.headers.get('Content-Type', '')}\r\nMIME-Version: 1.0\r\n\r\n").encode() + self.rfile.read(length)
        message = BytesParser(policy=default).parsebytes(envelope)
        fields, uploaded = {}, None
        for part in message.iter_parts():
            name = part.get_param("name", header="content-disposition")
            if not name: continue
            filename = part.get_filename()
            payload = part.get_payload(decode=True) or b""
            if filename and name == "image": uploaded = (filename, payload)
            else: fields[name] = payload.decode(part.get_content_charset() or "utf-8", errors="replace")
        prompt = fields.get("prompt", "").strip()
        if not prompt: return self.send_bytes(b"Enter a prompt.", "text/plain", 400)
        size = max(512, min(1536, int(fields.get("size", "1024"))))
        seed_text = fields.get("seed", "").strip()
        seed = int(seed_text) if seed_text else int.from_bytes(os.urandom(4), "little") & 0x7fffffff
        source = None
        if uploaded:
            filename, payload = uploaded
            extension = Path(filename).suffix.lower()
            if extension not in (".png", ".jpg", ".jpeg", ".webp"): return self.send_bytes(b"Use a PNG, JPEG, or WebP reference image.", "text/plain", 400)
            source = UPLOADS / f"{uuid.uuid4().hex}{extension}"
            source.write_bytes(payload)
        threading.Thread(target=generate, args=(prompt, size, seed, source), daemon=True).start()
        self.send_bytes(b'{"ok":true}', "application/json", 202)

    def log_message(self, fmt, *args):
        print("[WEB] " + fmt % args, flush=True)


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(); parser.add_argument("--host", default="0.0.0.0"); parser.add_argument("--port", type=int, default=8090); parser.add_argument("--open", action="store_true"); args = parser.parse_args()
    if args.open: threading.Timer(1.0, lambda: webbrowser.open(f"http://127.0.0.1:{args.port}")).start()
    print(f"Flux 2 Klein ready at http://{args.host}:{args.port}", flush=True)
    ThreadingHTTPServer((args.host, args.port), Handler).serve_forever()
