import json
import base64
import mimetypes
import os
import re
import subprocess
import threading
import time
import urllib.parse
from datetime import datetime
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

ROOT = Path(os.environ.get("LOCALAPPDATA", Path.home())) / "HyperBridge" / "OmniRig" / "Qwen-GGUF-Windows"
RUNTIME, MODELS, OUTPUTS = ROOT / "runtime", ROOT / "models", ROOT / "phone-outputs"
CONFIG = ROOT / "addon-config.json"
OUTPUTS.mkdir(parents=True, exist_ok=True)
TOKEN = json.loads(CONFIG.read_text(encoding="utf-8-sig"))["token"]
job_lock = threading.Lock()
latest_output = max(OUTPUTS.glob("qwen-phone-*.png"), key=lambda path: path.stat().st_mtime, default=None)
job = ({"state": "complete", "message": "Picture ready", "progress": 100, "image": f"/outputs/{latest_output.name}"}
       if latest_output else {"state": "ready", "message": "Ready", "progress": 0, "image": ""})
process = None
cancel_event = threading.Event()

def output_records(stream):
    """Yield CLI status records immediately for both CR and LF progress output."""
    record = []
    while True:
        char = stream.read(1)
        if char == "":
            if record: yield "".join(record)
            return
        if char in "\r\n":
            if record:
                yield "".join(record)
                record.clear()
        else:
            record.append(char)

HTML = r'''<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover"><meta name="theme-color" content="#07111f"><link rel="manifest" href="/manifest.webmanifest"><title>Qwen GGUF Windows</title><style>
*{box-sizing:border-box}body{margin:0;min-height:100vh;background:radial-gradient(circle at top,#172a48,#07111f 48%);color:#eaf6ff;font:15px system-ui,sans-serif}.app{max-width:720px;margin:auto;padding:24px 18px 40px}h1{margin:0;font-size:27px}header p{margin:6px 0 22px;color:#8fa8bf}.card{padding:17px;border:1px solid #27435d;border-radius:18px;background:#0b1828e8;box-shadow:0 18px 50px #0005}label{display:block;margin:0 0 8px;color:#8de6f1;font-size:12px;font-weight:700;text-transform:uppercase;letter-spacing:.08em}textarea,select{width:100%;border:1px solid #31506b;border-radius:12px;background:#06101c;color:#f4fbff;padding:13px;font:16px inherit}textarea{min-height:150px;resize:vertical}select{margin-top:13px}.actions,.photo-actions{display:flex;gap:10px;margin-top:14px}button{min-height:46px;flex:1;border:0;border-radius:12px;background:linear-gradient(135deg,#59d9f0,#75efb2);color:#06121c;font-weight:800;font-size:15px}button.secondary{background:#162b40;color:#c9eff6;border:1px solid #31506b}button.stop{flex:.55;background:#35202a;color:#ffb1bc;border:1px solid #743544}button:disabled{opacity:.45}.photo{display:none;margin-top:11px;grid-template-columns:76px minmax(0,1fr) auto;align-items:center;gap:10px;padding:9px;border:1px solid #28465e;border-radius:12px;background:#07131f}.photo img{width:76px;height:76px;object-fit:cover;border-radius:9px}.photo span{color:#b8d0df;overflow:hidden;text-overflow:ellipsis}.photo button{min-height:36px;padding:0 12px;flex:none}.status{margin-top:16px}.track{height:10px;overflow:hidden;border-radius:10px;background:#172b3d}.bar{height:100%;width:0;background:linear-gradient(90deg,#54d9ec,#75efb2);transition:.25s}.status p{color:#a9bfd0}.result{display:none;margin-top:16px}.result img{display:block;width:100%;border-radius:15px}.install{margin:0 0 14px;background:#16263a;color:#bfeeff;border:1px solid #31506b}@media(display-mode:standalone){.install{display:none}}</style></head><body><main class="app"><header><h1>Qwen GGUF Windows</h1><p>Private image generation through your Tailscale network.</p></header><button id="install" class="install" hidden>Install on Android</button><section class="card"><label for="prompt">What do you want to create?</label><textarea id="prompt" placeholder="Describe the picture..."></textarea><div class="photo-actions"><button id="camera" class="secondary">Take photo</button><button id="gallery" class="secondary">Choose from gallery</button></div><input id="cameraInput" type="file" accept="image/png,image/jpeg,image/webp" capture="environment" hidden><input id="galleryInput" type="file" accept="image/png,image/jpeg,image/webp" hidden><div id="photo" class="photo"><img id="photoPreview" alt="Selected source"><span id="photoName"></span><button id="clearPhoto" class="stop">Remove</button></div><select id="size"><option value="768">768 × 768</option><option value="1024" selected>1024 × 1024</option><option value="1280">1280 × 1280</option></select><div class="actions"><button id="generate">Generate</button><button id="stop" class="stop" disabled>Stop</button></div><div class="status"><div class="track"><div id="bar" class="bar"></div></div><p id="status">Ready</p></div><div id="result" class="result"><img id="image" alt="Generated image"><p><a id="download" style="color:#83e8f1" download>Download picture</a></p></div></section></main><script>
const q=new URLSearchParams(location.search),provided=q.get('key');if(provided){localStorage.setItem('hb-qwen-key',provided);history.replaceState({},'',location.pathname)}const key=localStorage.getItem('hb-qwen-key')||'';const $=id=>document.getElementById(id);let installPrompt=null,imageData='';navigator.serviceWorker?.register('/sw.js');addEventListener('beforeinstallprompt',e=>{e.preventDefault();installPrompt=e;$('install').hidden=false});$('install').onclick=async()=>{if(installPrompt){installPrompt.prompt();await installPrompt.userChoice;installPrompt=null;$('install').hidden=true}else alert('Open your browser menu and choose Install app or Add to Home screen.')};$('camera').onclick=()=>$('cameraInput').click();$('gallery').onclick=()=>$('galleryInput').click();function selectedPhoto(file){if(!file)return;if(file.size>20*1024*1024){$('status').textContent='The selected picture is larger than 20 MB.';return}const reader=new FileReader();reader.onload=()=>{imageData=reader.result;$('photoPreview').src=imageData;$('photoName').textContent=file.name||'Camera photo';$('photo').style.display='grid'};reader.readAsDataURL(file)}$('cameraInput').onchange=e=>selectedPhoto(e.target.files[0]);$('galleryInput').onchange=e=>selectedPhoto(e.target.files[0]);$('clearPhoto').onclick=()=>{imageData='';$('cameraInput').value='';$('galleryInput').value='';$('photo').style.display='none';$('photoPreview').removeAttribute('src')};async function api(path,options={}){options.cache='no-store';options.headers={...(options.headers||{}),Authorization:'Bearer '+key};const r=await fetch(path,options);if(!r.ok)throw new Error((await r.json().catch(()=>({}))).error||'Request failed');return r.json()}let timer,polling=false;async function poll(){if(!key||polling)return;polling=true;try{const s=await api('/api/status?now='+Date.now());$('status').textContent=s.message;$('bar').style.width=s.progress+'%';if(s.state==='complete'){clearInterval(timer);timer=null;$('generate').disabled=false;$('stop').disabled=true;const url=s.image+'?key='+encodeURIComponent(key)+'&t='+Date.now();$('image').src=url;$('download').href=url;$('result').style.display='block'}else if(s.state==='failed'||s.state==='stopped'||s.state==='ready'){clearInterval(timer);timer=null;$('generate').disabled=false;$('stop').disabled=true}else{$('generate').disabled=true;$('stop').disabled=false}}catch(e){$('status').textContent=e.message}finally{polling=false}}$('generate').onclick=async()=>{const prompt=$('prompt').value.trim();if(!prompt)return;$('generate').disabled=true;$('stop').disabled=false;$('result').style.display='none';try{await api('/api/generate',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({prompt,size:Number($('size').value),image:imageData})});clearInterval(timer);timer=setInterval(poll,1000);poll()}catch(e){$('status').textContent=e.message;$('generate').disabled=false;$('stop').disabled=false;poll()}};$('stop').onclick=async()=>{clearInterval(timer);timer=null;$('stop').disabled=true;$('status').textContent='Stopping…';try{await api('/api/stop',{method:'POST'});for(let i=0;i<20;i++){const s=await api('/api/status?now='+Date.now());$('status').textContent=s.message;$('bar').style.width=s.progress+'%';if(s.state==='stopped'||s.state==='ready'||s.state==='failed'){ $('generate').disabled=false;return }await new Promise(r=>setTimeout(r,250))}throw new Error('Qwen did not stop within 5 seconds.')}catch(e){$('status').textContent='Stop failed: '+e.message;$('stop').disabled=false}};if(key)poll();else $('status').textContent='Open this app from the HyperBridge QR code.';addEventListener('pageshow',poll);addEventListener('focus',poll);addEventListener('online',poll);document.addEventListener('visibilitychange',()=>{if(!document.hidden)poll()});setInterval(()=>{if(!document.hidden)poll()},5000);
</script></body></html>'''
ICON = '''<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512"><rect width="512" height="512" rx="110" fill="#07111f"/><circle cx="256" cy="256" r="168" fill="#674fe0"/><path fill="#79efd0" d="M145 256l111-111 111 111-111 111z"/><circle cx="256" cy="256" r="55" fill="#07111f"/></svg>'''

def authorized(handler):
    query = urllib.parse.parse_qs(urllib.parse.urlparse(handler.path).query)
    return handler.headers.get("Authorization") == f"Bearer {TOKEN}" or query.get("key", [""])[0] == TOKEN

def generate(prompt, size, input_image=None):
    global process
    try:
        cli = next(RUNTIME.rglob("sd-cli.exe"), None)
        files = [MODELS / "qwen-image-2.1-Q4_K_M.gguf", MODELS / "qwen_image_2.1_vae_bf16.safetensors", MODELS / "Qwen3-VL-8B-Instruct-UD-Q4_K_XL.gguf"]
        if not cli or not all(path.is_file() for path in files): raise RuntimeError("Qwen GGUF Windows is incomplete. Reinstall the deployment rig first.")
        output = OUTPUTS / f"qwen-phone-{datetime.now():%Y%m%d-%H%M%S}.png"
        command = [str(cli), "--diffusion-model", str(files[0]), "--vae", str(files[1]), "--llm", str(files[2]), "-p", prompt, "--steps", "20", "--cfg-scale", "6.0", "--sampling-method", "euler", "-W", str(size), "-H", str(size), "--diffusion-fa", "--offload-to-cpu", "-o", str(output), "-v"]
        if input_image:
            vision = MODELS / "mmproj-BF16.gguf"
            if not vision.is_file(): raise RuntimeError("The Qwen vision projector is missing. Reinstall Qwen GGUF Windows first.")
            command.extend(["--llm_vision", str(vision), "-r", str(input_image)])
        process = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, encoding="utf-8", errors="replace", creationflags=getattr(subprocess,"CREATE_NO_WINDOW",0))
        if cancel_event.is_set():
            subprocess.run(["taskkill", "/PID", str(process.pid), "/T", "/F"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, creationflags=getattr(subprocess,"CREATE_NO_WINDOW",0))
            process.wait()
            process = None
            job.update(state="stopped", message="Stopped", progress=0, image="")
            return
        job.update(state="loading", message="Loading the Qwen GGUF model on the GPU", progress=5, image="", started_at=time.time())
        for line in output_records(process.stdout):
            if cancel_event.is_set():
                subprocess.run(["taskkill", "/PID", str(process.pid), "/T", "/F"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, creationflags=getattr(subprocess,"CREATE_NO_WINDOW",0))
                break
            lower = line.lower()
            match = re.search(r"(?:step\s*)?(\d+)\s*/\s*(\d+)\b", lower)
            percent = re.search(r"(?<!\d)(\d{1,3}(?:\.\d+)?)%", lower)
            if match and int(match.group(2)) > 0:
                current, total = int(match.group(1)), int(match.group(2))
                if total == 20 or any(word in lower for word in ("sample", "diffusion step", "generating")):
                    value = min(99, 20 + round(79 * current / total))
                    job.update(state="generating", message=f"Generating · step {current} of {total}", progress=value)
                else:
                    value = min(19, 5 + round(14 * current / total))
                    job.update(state="loading", message=f"Loading model files · {current} of {total}", progress=value)
            elif percent and any(word in lower for word in ("sample", "step", "diffusion", "generate")):
                value = min(99, 20 + round(0.79 * float(percent.group(1))))
                job.update(state="generating", message=f"Generating · {percent.group(1)}%", progress=value)
            elif "loading diffusion" in lower:
                job.update(message="Loading the Qwen denoiser", progress=max(job["progress"], 8))
            elif "loading llm" in lower or "text encoder" in lower:
                job.update(message="Loading the text encoder", progress=max(job["progress"], 12))
            elif "loading vae" in lower:
                job.update(message="Loading the VAE", progress=max(job["progress"], 16))
        code = process.wait(); process = None
        if cancel_event.is_set() or job["state"] == "stopped":
            job.update(state="stopped", message="Stopped", progress=0, image="")
            return
        if code or not output.is_file(): raise RuntimeError(f"The generator stopped with exit code {code}.")
        job.update(state="complete", message="Picture ready", progress=100, image=f"/outputs/{output.name}")
    except Exception as exc:
        process = None; job.update(state="failed", message=str(exc), progress=0, image="")
    finally:
        if input_image:
            try: Path(input_image).unlink(missing_ok=True)
            except OSError: pass
        job_lock.release()

class Handler(BaseHTTPRequestHandler):
    def send_bytes(self, data, content_type, status=200):
        self.send_response(status); self.send_header("Content-Type",content_type); self.send_header("Cache-Control","no-store"); self.end_headers(); self.wfile.write(data)
    def json(self, value, status=200): self.send_bytes(json.dumps(value).encode(),"application/json",status)
    def do_GET(self):
        path=urllib.parse.urlparse(self.path).path
        if path=="/": return self.send_bytes(HTML.encode(),"text/html; charset=utf-8")
        if path=="/manifest.webmanifest": return self.json({"name":"Qwen GGUF Windows","short_name":"Qwen GGUF","start_url":"/","display":"standalone","background_color":"#07111f","theme_color":"#07111f","icons":[{"src":"/icon.svg","sizes":"any","type":"image/svg+xml","purpose":"any maskable"}]})
        if path=="/icon.svg": return self.send_bytes(ICON.encode(),"image/svg+xml")
        if path=="/sw.js": return self.send_bytes(b"self.addEventListener('install',e=>self.skipWaiting());self.addEventListener('activate',e=>e.waitUntil(clients.claim()));", "application/javascript")
        if not authorized(self): return self.json({"error":"Invalid HyperBridge access key"},401)
        if path=="/api/status":
            status=dict(job)
            if status.get("state")=="loading" and status.get("started_at"):
                elapsed=max(0,int(time.time()-status["started_at"]))
                status["message"]=f'{status["message"]} · {elapsed}s'
                status["progress"]=max(status["progress"],min(19,5+elapsed//12))
            status.pop("started_at",None)
            return self.json(status)
        if path.startswith("/outputs/"):
            file=OUTPUTS/Path(path).name
            if file.is_file(): return self.send_bytes(file.read_bytes(),mimetypes.guess_type(file.name)[0] or "image/png")
        self.json({"error":"Not found"},404)
    def do_POST(self):
        global process
        if not authorized(self): return self.json({"error":"Invalid HyperBridge access key"},401)
        path=urllib.parse.urlparse(self.path).path
        if path=="/api/stop":
            cancel_event.set()
            job.update(state="stopped",message="Stopped",progress=0,image="")
            if process and process.poll() is None:
                subprocess.run(["taskkill", "/PID", str(process.pid), "/T", "/F"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, creationflags=getattr(subprocess,"CREATE_NO_WINDOW",0))
            deadline=time.time()+10
            while job_lock.locked() and time.time()<deadline: time.sleep(.05)
            return self.json({"ok":True})
        if path!="/api/generate": return self.json({"error":"Not found"},404)
        if not job_lock.acquire(False): return self.json({"error":"A picture is already being generated"},409)
        try:
            cancel_event.clear()
            body=json.loads(self.rfile.read(int(self.headers.get("Content-Length","0"))) or b"{}")
            prompt=str(body.get("prompt","")).strip(); size=int(body.get("size",1024)); input_image=None
            if not prompt or len(prompt)>4000 or size not in (768,1024,1280): raise ValueError("Enter a valid prompt and resolution.")
            image_data=str(body.get("image", ""))
            if image_data:
                match=re.fullmatch(r"data:image/(png|jpeg|webp);base64,([A-Za-z0-9+/=\r\n]+)", image_data)
                if not match: raise ValueError("Choose a JPG, PNG, or WebP picture.")
                decoded=base64.b64decode(match.group(2), validate=True)
                if len(decoded)>20*1024*1024: raise ValueError("The selected picture is larger than 20 MB.")
                suffix={"png":"png","jpeg":"jpg","webp":"webp"}[match.group(1)]
                input_image=OUTPUTS/f"phone-input-{datetime.now():%Y%m%d-%H%M%S-%f}.{suffix}"
                input_image.write_bytes(decoded)
            threading.Thread(target=generate,args=(prompt,size,input_image),daemon=True).start(); self.json({"ok":True},202)
        except Exception as exc: job_lock.release(); self.json({"error":str(exc)},400)
    def log_message(self, *_): pass

ThreadingHTTPServer(("0.0.0.0",8765),Handler).serve_forever()
