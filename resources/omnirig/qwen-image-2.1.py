import multiprocessing as mp
import os
import queue
from datetime import datetime
from pathlib import Path
import tkinter as tk
from tkinter import filedialog, messagebox, ttk

ROOT = Path(os.environ.get("LOCALAPPDATA", Path.home())) / "HyperBridge" / "OmniRig" / "Qwen-Image-2.1"
os.environ.setdefault("HF_HOME", str(ROOT / "models"))
MODEL_ID = "Qwen/Qwen-Image-2.1"
INFERENCE_STEPS = 40


def qwen_worker(command_queue, status_queue, use_offload):
    """Keep the model loaded between images and report real diffusion progress."""
    try:
        status_queue.put(("loading", "Loading Qwen-Image 2.1…"))
        os.environ.setdefault("PYTORCH_CUDA_ALLOC_CONF", "expandable_segments:True")
        import torch
        from diffusers import QwenImage21Pipeline
        if not torch.cuda.is_available():
            raise RuntimeError("CUDA is unavailable. Install a compatible NVIDIA driver.")

        vram_gb = torch.cuda.get_device_properties(0).total_memory / (1024 ** 3)
        effective_offload = use_offload or vram_gb < 36
        if effective_offload and not use_offload:
            status_queue.put(("offload", vram_gb))
        pipe = QwenImage21Pipeline.from_pretrained(MODEL_ID, torch_dtype=torch.bfloat16)
        if effective_offload:
            pipe.enable_model_cpu_offload()
        else:
            pipe.to("cuda")
        if hasattr(pipe, "enable_vae_slicing"):
            pipe.enable_vae_slicing()
        if hasattr(pipe, "enable_vae_tiling"):
            pipe.enable_vae_tiling()
        status_queue.put(("ready",))

        while True:
            command = command_queue.get()
            if command.get("type") == "shutdown":
                return
            if command.get("type") != "generate":
                continue

            total_steps = command["steps"]
            status_queue.put(("generating", total_steps))

            def report_step(_pipeline, step_index, _timestep, callback_kwargs):
                status_queue.put(("step", step_index + 1, total_steps))
                return callback_kwargs

            options = {
                "prompt": command["prompt"],
                "width": command["pixels"],
                "height": command["pixels"],
                "num_inference_steps": total_steps,
                "generator": torch.Generator("cuda").manual_seed(torch.seed()),
                "callback_on_step_end": report_step,
            }
            if command["input_image"]:
                from PIL import Image
                options["image"] = Image.open(command["input_image"]).convert("RGBA")

            image = pipe(**options).images[0]
            output_folder = Path(command["output"])
            output_folder.mkdir(parents=True, exist_ok=True)
            output_path = output_folder / f"qwen-image-{datetime.now():%Y%m%d-%H%M%S}.png"
            image.save(output_path)
            status_queue.put(("complete", str(output_path)))
    except BaseException as exc:
        status_queue.put(("error", str(exc) or exc.__class__.__name__))


class QwenImageApp(tk.Tk):
    def __init__(self):
        super().__init__()
        self.title("OmniRig · Qwen-Image 2.1")
        self.geometry("760x620")
        self.minsize(650, 560)
        self.output = tk.StringVar(value=str(Path.home() / "Pictures" / "Qwen-Image-2.1"))
        self.input_image = tk.StringVar()
        self.size = tk.StringVar(value="1024")
        self.offload = tk.BooleanVar(value=False)
        self.transparent = tk.BooleanVar(value=False)
        self.status = tk.StringVar(value="Ready. The 33 GB model downloads on the first generation.")
        self.loading_text = tk.StringVar(value="Loading: waiting")
        self.generating_text = tk.StringVar(value="Generating: waiting")
        self.worker = None
        self.command_queue = None
        self.status_queue = None
        self.model_ready = False
        self.pending_command = None
        self.busy = False
        self.loading_cycle = 0
        self._build()
        self.protocol("WM_DELETE_WINDOW", self._close)
        self.after(100, self._poll_worker)

    def _build(self):
        frame = ttk.Frame(self, padding=20)
        frame.pack(fill="both", expand=True)
        ttk.Label(frame, text="Qwen-Image 2.1", font=("Segoe UI", 22, "bold")).pack(anchor="w")
        ttk.Label(frame, text="Direct Diffusers image generation · no ComfyUI").pack(anchor="w", pady=(0, 16))
        ttk.Label(frame, text="Prompt").pack(anchor="w")
        self.prompt = tk.Text(frame, height=8, wrap="word", font=("Segoe UI", 11))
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
        ttk.Combobox(options, textvariable=self.size, values=("1024", "1536", "2048"), width=8, state="readonly").pack(side="left", padx=(8, 20))
        ttk.Checkbutton(options, text="CPU offload", variable=self.offload).pack(side="left")
        ttk.Checkbutton(options, text="Transparent", variable=self.transparent).pack(side="left", padx=12)

        progress = ttk.LabelFrame(frame, text="Progress", padding=(12, 8))
        progress.pack(fill="x", pady=(0, 10))
        ttk.Label(progress, textvariable=self.loading_text).pack(anchor="w")
        self.loading_bar = ttk.Progressbar(progress, mode="determinate", maximum=100)
        self.loading_bar.pack(fill="x", pady=(3, 8))
        ttk.Label(progress, textvariable=self.generating_text).pack(anchor="w")
        self.generating_bar = ttk.Progressbar(progress, mode="determinate", maximum=INFERENCE_STEPS)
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

    def _new_worker(self):
        context = mp.get_context("spawn")
        self.command_queue = context.Queue()
        self.status_queue = context.Queue()
        self.worker = context.Process(
            target=qwen_worker,
            args=(self.command_queue, self.status_queue, self.offload.get()),
            daemon=True,
        )
        self.worker.start()

    def _start(self):
        prompt = self.prompt.get("1.0", "end").strip()
        if not prompt:
            messagebox.showwarning("Prompt required", "Enter a description of the image to generate.")
            return
        if self.transparent.get() and not self.input_image.get():
            prompt = f"This is an RGBA image with transparency. {prompt}. The image has alpha channel and the background is transparent."
        self.pending_command = {
            "type": "generate",
            "prompt": prompt,
            "pixels": int(self.size.get()),
            "steps": INFERENCE_STEPS,
            "input_image": self.input_image.get(),
            "output": self.output.get(),
        }
        self.busy = True
        self.generate.configure(state="disabled")
        self.stop.configure(text="Stop Loading", state="normal")
        self.generating_bar["value"] = 0
        self.generating_text.set("Generating: waiting for model")

        if self.worker is None or not self.worker.is_alive() or not self.model_ready:
            self._dispose_worker()
            self.model_ready = False
            self.loading_text.set("Loading: starting…")
            self.loading_cycle += 1
            cycle = self.loading_cycle
            self.loading_bar.configure(mode="determinate", maximum=100, value=2)
            self.status.set("Loading Qwen-Image 2.1 (first use downloads about 33 GB)…")
            # Yield back to Tk before spawning so Stop is clickable immediately.
            self.after(10, self._launch_worker_if_needed)
            self.after(250, lambda: self._advance_loading(cycle))
        else:
            self.command_queue.put(self.pending_command)
            self.pending_command = None

    def _launch_worker_if_needed(self):
        if self.busy and self.pending_command is not None and self.worker is None:
            self._new_worker()

    def _advance_loading(self, cycle):
        if cycle != self.loading_cycle or not self.busy or self.model_ready:
            return
        current = int(float(self.loading_bar["value"]))
        if current < 92:
            self.loading_bar["value"] = current + 1
        self.after(350, lambda: self._advance_loading(cycle))

    def _poll_worker(self):
        if self.status_queue is not None:
            while True:
                try:
                    message = self.status_queue.get_nowait()
                except (queue.Empty, OSError, EOFError):
                    break
                self._handle_worker_message(message)
        if self.busy and self.worker is not None and not self.worker.is_alive():
            exit_code = self.worker.exitcode
            if not self.model_ready:
                self._failed(
                    "The Qwen-Image model loader was stopped by a native PyTorch memory failure. "
                    "Windows needs at least a 48 GB page file for this 31 GB model on this VM. "
                    f"Worker exit code: {exit_code}."
                )
            else:
                self._failed(f"The Qwen-Image process stopped unexpectedly (worker exit code {exit_code}).")
        self.after(100, self._poll_worker)

    def _handle_worker_message(self, message):
        kind = message[0]
        if kind == "loading":
            self.loading_text.set("Loading: model and GPU files")
            self.status.set(message[1])
        elif kind == "offload":
            vram_gb = message[1]
            self.loading_text.set("Loading: fitting model to available GPU memory")
            self.status.set(f"Your GPU has {vram_gb:.0f} GB VRAM; automatic CPU offload is preventing an out-of-memory crash. CUDA remains active.")
        elif kind == "ready":
            self.model_ready = True
            self.loading_bar.configure(mode="determinate", maximum=100, value=100)
            self.loading_text.set("Loading: complete")
            if self.pending_command is not None:
                self.command_queue.put(self.pending_command)
                self.pending_command = None
        elif kind == "generating":
            total = message[1]
            self.stop.configure(text="Stop Generation", state="normal")
            self.generating_bar.configure(maximum=total, value=0)
            self.generating_text.set(f"Generating: 0 of {total} steps · 0%")
            self.status.set("Generating image…")
        elif kind == "step":
            current, total = message[1], message[2]
            self.generating_bar["value"] = current
            self.generating_text.set(f"Generating: {current} of {total} steps · {round(current * 100 / total)}%")
        elif kind == "complete":
            path = message[1]
            self.busy = False
            self.generating_bar["value"] = INFERENCE_STEPS
            self.generating_text.set("Generating: complete · 100%")
            self.status.set(f"Saved: {path}")
            self.generate.configure(state="normal")
            self.stop.configure(text="Stop", state="disabled")
            os.startfile(path)
        elif kind == "error":
            self.model_ready = False
            self._failed(message[1])

    def _failed(self, error):
        was_busy = self.busy
        self.busy = False
        self.pending_command = None
        self.loading_cycle += 1
        self.loading_bar.configure(mode="determinate", maximum=100, value=0)
        self.loading_text.set("Loading: failed")
        self.generating_text.set("Generating: stopped")
        self.generate.configure(state="normal")
        self.stop.configure(text="Stop", state="disabled")
        self.status.set(f"Generation failed: {error}")
        if was_busy:
            messagebox.showerror("Qwen-Image 2.1", error)

    def _stop(self):
        if not self.busy:
            return
        self.busy = False
        self.pending_command = None
        self.loading_cycle += 1
        self._dispose_worker(force=True)
        self.model_ready = False
        self.loading_bar.configure(mode="determinate", maximum=100, value=0)
        self.generating_bar["value"] = 0
        self.loading_text.set("Loading: stopped")
        self.generating_text.set("Generating: stopped")
        self.status.set("Stopped. The model will reload when you generate again.")
        self.generate.configure(state="normal")
        self.stop.configure(text="Stop", state="disabled")

    def _dispose_worker(self, force=False):
        worker = self.worker
        if worker is not None and worker.is_alive():
            if force:
                worker.terminate()
            elif self.command_queue is not None:
                try:
                    self.command_queue.put_nowait({"type": "shutdown"})
                    worker.join(timeout=0.5)
                except (OSError, ValueError):
                    pass
                if worker.is_alive():
                    worker.terminate()
            # Never make the Tk button wait for a large CUDA process to unwind.
            if not force:
                worker.join(timeout=1)
        for work_queue in (self.command_queue, self.status_queue):
            if work_queue is not None:
                try:
                    work_queue.close()
                    work_queue.cancel_join_thread()
                except (OSError, ValueError):
                    pass
        self.worker = None
        self.command_queue = None
        self.status_queue = None

    def _close(self):
        self._dispose_worker()
        self.destroy()


if __name__ == "__main__":
    mp.freeze_support()
    QwenImageApp().mainloop()
