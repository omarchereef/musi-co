"""Stands in for ACE-Step's own server in the tests of ace.rs: the same addresses and answers, and no model."""
import http.server
import io
import json
import os
import sys
import urllib.parse
import wave

asked = {}


class H(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def send(self, b, kind="application/json"):
        self.send_response(200)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(b)))
        self.end_headers()
        self.wfile.write(b)

    def data(self, d):
        self.send(json.dumps({"data": d, "code": 200, "error": None}).encode())

    def do_GET(self):
        if self.path == "/health":
            return self.data({"status": "ok", "models_initialized": True})
        assert urllib.parse.unquote(self.path) == "/v1/audio?path=/a b.wav"
        b = io.BytesIO()
        with wave.open(b, "wb") as w:
            w.setnchannels(2)
            w.setsampwidth(2)
            w.setframerate(48000)
            w.writeframes(b"\0\1" * 96000)
        self.send(b.getvalue(), "audio/wav")

    def do_POST(self):
        v = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        if self.path == "/release_task":
            assert v["audio_format"] == "wav" and v["lyrics"] == "[Instrumental]" and v["bpm"] > 0
            assert os.environ["ACESTEP_NO_INIT"] == "false" and os.environ["ACESTEP_INIT_LLM"] == "false"
            asked["t"] = [v["prompt"], 0]
            return self.data({"task_id": "t", "status": "queued"})
        assert v["task_id_list"] == ["t"]
        t = asked["t"]
        t[1] += 1
        if t[0] == "crash":
            print("torch.OutOfMemoryError: CUDA out of memory", flush=True)
            os._exit(3)
        if t[0] == "bad":
            n, r = 2, {"error": "no such style"}
        elif t[0] == "long":
            n, r = 0, {"progress": 0.1, "stage": "Thinking"}
        elif t[1] == 1:
            n, r = 0, {"progress": 0.5, "stage": "Decoding"}
        else:
            n, r = 1, {"file": "/v1/audio?path=%2Fa%20b.wav"}
        self.data([{"task_id": "t", "status": n, "result": json.dumps([r])}])


http.server.ThreadingHTTPServer(("127.0.0.1", int(sys.argv[sys.argv.index("--port") + 1])), H).serve_forever()
