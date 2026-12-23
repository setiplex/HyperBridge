import os
import queue
import re
import subprocess
import threading
from datetime import datetime
from pathlib import Path
import tkinter as tk
from tkinter import filedialog, messagebox, ttk

ROOT = Path(os.environ.get("LOCALAPPDATA", Path.home())) / "HyperBridge" / "OmniRig" / "Qwen-GGUF-Windows"
RUNTIME = ROOT / "runtime"
MODELS = ROOT / "models"


def output_records(stream):
    """Yield CLI status records immediately for both CR and LF progress output."""
    record = []
    while True:
        char = stream.read(1)
        if char == "":
            if record:
                yield "".join(record)
            return
        if char in "\r\n":
            if record:
                yield "".join(record)
                record.clear()
        else:
            record.append(char)


class QwenGgufApp(tk.Tk):
    def __init__(self):
        super().__init__()
        self.title("OmniRig · Qwen GGUF Windows")
        self.geometry("760x620")
        self.minsize(650, 560)
        self.output = tk.StringVar(value=str(Path.home() / "Pictures" / "Qwen-GGUF-Windows"))
        self.input_image = tk.StringVar()
        self.size = tk.StringVar(value="1024")
        self.status = tk.StringVar(value="Ready · Q4_K_M · CUDA · 20 steps")
        self.loading_text = tk.StringVar(value="Loading: waiting")
        self.generating_text = tk.StringVar(value="Generating: waiting")
        self.events = queue.Queue()
        self.process = None
        self.stop_requested = False
        self._build()
        self.protocol("WM_DELETE_WINDOW", self._close)
        self.after(100, self._poll)

    def _build(self):
        frame = ttk.Frame(self, padding=20)
        frame.pack(fill="both", expand=True)
        ttk.Label(frame, text="Qwen-Image 2.1 GGUF", font=("Segoe UI", 22, "bold")).pack(anchor="w")
        ttk.Label(frame, text="Q4_K_M · stable-diffusion.cpp · NVIDIA CUDA").pack(anchor="w", pady=(0, 16))
        ttk.Label(frame, text="Prompt").pack(anchor="w")
        self.prompt = tk.Text(frame, height=10, wrap="word", font=("Segoe UI", 11))
        self.prompt.pack(fill="both", expand=True, pady=(5, 12))

        source = ttk.Frame(frame)
        source.pack(fill="x", pady=(0, 8))
        ttk.Label(source, text="Edit image (optional)").pack(side="left")
        ttk.Entry(source, textvariable=self.input_image).pack(side="left", fill="x", expand=True, padx=8)
        ttk.Button(source, text="Choose", command=self._choose_input).pack(side="left")
        ttk.Button(source, text="Clear", command=lambda: self.input_image.set("")).pack(side="left", padx=(5, 0))

        row = ttk.Frame(frame)
        row.pack(fill="x")
        ttk.Label(row, text="Output").pack(side="left")
        ttk.Entry(row, textvariable=self.output).pack(side="left", fill="x", expand=True, padx=8)
        ttk.Button(row, text="Browse", command=self._browse).pack(side="left")
        options = ttk.Frame(frame)
        options.pack(fill="x", pady=12)
        ttk.Label(options, text="Resolution").pack(side="left")
        ttk.Combobox(options, textvariable=self.size, values=("768", "1024", "1280"), width=8, state="readonly").pack(side="left", padx=(8, 20))
        ttk.Label(options, text="20 steps · CFG 6.0 · Euler").pack(side="left")

        progress = ttk.LabelFrame(frame, text="Progress", padding=(12, 8))
        progress.pack(fill="x", pady=(0, 10))
        ttk.Label(progress, textvariable=self.loading_text).pack(anchor="w")
        self.loading_bar = ttk.Progressbar(progress, mode="determinate", maximum=100)
        self.loading_bar.pack(fill="x", pady=(3, 8))
        ttk.Label(progress, textvariable=self.generating_text).pack(anchor="w")
        self.generating_bar = ttk.Progressbar(progress, mode="determinate", maximum=20)
        self.generating_bar.pack(fill="x", pady=(3, 0))

        controls = ttk.Frame(frame)
        controls.pack(fill="x")
        self.stop = ttk.Button(controls, text="Stop", command=self._stop, state="disabled")
        self.stop.pack(side="right")
        self.generate = ttk.Button(controls, text="Generate", command=self._start)
        self.generate.pack(side="right", padx=(0, 8))
        ttk.Label(frame, textvariable=self.status, wraplength=710).pack(anchor="w", pady=(8, 0))

    def _browse(self):
        selected = filedialog.askdirectory(initialdir=self.output.get())
        if selected:
            self.output.set(selected)

    def _choose_input(self):
        selected = filedialog.askopenfilename(filetypes=(("Images", "*.png;*.jpg;*.jpeg;*.webp"), ("All files", "*.*")))
        if selected:
            self.input_image.set(selected)

    def _start(self):
        prompt = self.prompt.get("1.0", "end").strip()
        if not prompt:
            messagebox.showwarning("Prompt required", "Enter a description of the image to generate.")
            return
        cli = next(RUNTIME.rglob("sd-cli.exe"), None)
        files = {
            "denoiser": MODELS / "qwen-image-2.1-Q4_K_M.gguf",
            "vae": MODELS / "qwen_image_2.1_vae_bf16.safetensors",
            "encoder": MODELS / "Qwen3-VL-8B-Instruct-UD-Q4_K_XL.gguf",
            "vision": MODELS / "mmproj-BF16.gguf",
        }
        missing = [str(path) for path in ([cli] if cli is None else []) + [path for path in files.values() if not path.is_file()]]
        if cli is None or missing:
            messagebox.showerror("Qwen GGUF Windows", "The GGUF runtime is incomplete. Run the Qwen GGUF Windows OmniRig installation again.")
            return
        folder = Path(self.output.get())
        folder.mkdir(parents=True, exist_ok=True)
        output_path = folder / f"qwen-gguf-{datetime.now():%Y%m%d-%H%M%S}.png"
        pixels = self.size.get()
        command = [str(cli), "--diffusion-model", str(files["denoiser"]), "--vae", str(files["vae"]),
                   "--llm", str(files["encoder"]), "-p", prompt, "--steps", "20", "--cfg-scale", "6.0",
                   "--sampling-method", "euler", "-W", pixels, "-H", pixels, "--diffusion-fa",
                   "--offload-to-cpu", "-o", str(output_path), "-v"]
        if self.input_image.get():
            command.extend(["--llm_vision", str(files["vision"]), "-r", self.input_image.get()])
        self.stop_requested = False
        self.generate.configure(state="disabled")
        self.stop.configure(text="Stop Loading", state="normal")
        self.loading_bar["value"] = 2
        self.generating_bar["value"] = 0
        self.loading_text.set("Loading: starting GGUF runtime")
        self.generating_text.set("Generating: waiting for model")
        self.status.set("Loading Q4_K_M model files into the CUDA runtime…")
        threading.Thread(target=self._run, args=(command, output_path), daemon=True).start()

    def _run(self, command, output_path):
        try:
            flags = getattr(subprocess, "CREATE_NO_WINDOW", 0)
            self.process = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                            text=True, encoding="utf-8", errors="replace", bufsize=1,
                                            creationflags=flags)
            for line in output_records(self.process.stdout):
                self.events.put(("line", line.strip()))
            exit_code = self.process.wait()
            if self.stop_requested:
                self.events.put(("stopped",))
            elif exit_code != 0:
                self.events.put(("error", f"GGUF generator exited with code {exit_code}."))
            elif output_path.is_file():
                self.events.put(("complete", str(output_path)))
            else:
                self.events.put(("error", "Generation finished without creating an image."))
        except Exception as exc:
            self.events.put(("error", str(exc)))
        finally:
            self.process = None

    def _handle_line(self, line):
        lower = line.lower()
        stages = (("loading diffusion", 22, "denoiser"), ("loading vae", 44, "VAE"),
                  ("loading llm", 64, "text encoder"), ("offload", 82, "CUDA layers"))
        for marker, value, label in stages:
            if marker in lower and value > self.loading_bar["value"]:
                self.loading_bar["value"] = value
                self.loading_text.set(f"Loading: {label}")
        match = re.search(r"(?:step\s*)?(\d+)\s*/\s*(\d+)\b", lower)
        percent = re.search(r"\b(\d{1,3})%", lower)
        if match and int(match.group(2)) != 20 and not any(word in lower for word in ("sampling", "diffusion step", "generating")):
            current, total = int(match.group(1)), int(match.group(2))
            self.loading_bar["value"] = min(99, round(current * 100 / total))
            self.loading_text.set(f"Loading: model files · {current} of {total}")
            self.status.set("Loading Qwen model files into memory…")
            return
        if match or ("sampling" in lower and percent):
            total = int(match.group(2)) if match else 20
            step = round(int(match.group(1)) * 20 / total) if match and total else min(20, round(int(percent.group(1)) / 5))
            self.loading_bar["value"] = 100
            self.loading_text.set("Loading: complete")
            self.stop.configure(text="Stop Generation")
            self.generating_bar["value"] = step
            shown_step = int(match.group(1)) if match else step
            shown_total = total if match else 20
            self.generating_text.set(f"Generating: {shown_step} of {shown_total} steps · {round(step * 5)}%")
            self.status.set("Generating image on the NVIDIA GPU…")

    def _poll(self):
        while True:
            try:
                event = self.events.get_nowait()
            except queue.Empty:
                break
            if event[0] == "line":
                self._handle_line(event[1])
            elif event[0] == "complete":
                self.loading_bar["value"] = 100
                self.generating_bar["value"] = 20
                self.generating_text.set("Generating: complete · 100%")
                self.status.set(f"Saved: {event[1]}")
                self._ready()
                os.startfile(event[1])
            elif event[0] == "stopped":
                self.loading_text.set("Loading: stopped")
                self.generating_text.set("Generating: stopped")
                self.status.set("Stopped.")
                self._ready()
            elif event[0] == "error":
                self.status.set(f"Generation failed: {event[1]}")
                self._ready()
                messagebox.showerror("Qwen GGUF Windows", event[1])
        self.after(100, self._poll)

    def _ready(self):
        self.generate.configure(state="normal")
        self.stop.configure(text="Stop", state="disabled")

    def _stop(self):
        self.stop_requested = True
        process = self.process
        if process is not None and process.poll() is None:
            process.terminate()
            self.after(1500, lambda: process.kill() if process.poll() is None else None)
        self.stop.configure(state="disabled")
        self.status.set("Stopping the GGUF generator…")

    def _close(self):
        self._stop()
        self.destroy()


if __name__ == "__main__":
    QwenGgufApp().mainloop()
