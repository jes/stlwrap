import init, { wrap_stl_bytes_wasm_with_progress } from "./wasm/stlwrap.js";

let initPromise = null;

async function ensureInit() {
  if (!initPromise) {
    initPromise = init();
  }
  await initPromise;
}

ensureInit()
  .then(() => {
    self.postMessage({ type: "ready" });
  })
  .catch((err) => {
    self.postMessage({ type: "error", jobId: -1, error: String(err) });
  });

self.onmessage = async (event) => {
  const msg = event.data;
  if (msg.type !== "wrap") {
    return;
  }
  try {
    await ensureInit();
    const onProgress = (done, total) => {
      self.postMessage({ type: "progress", jobId: msg.jobId, done, total });
    };
    const output = wrap_stl_bytes_wasm_with_progress(
      msg.input,
      msg.maxLength,
      msg.angleAxis,
      msg.radiusAxis,
      msg.originX,
      msg.originY,
      msg.originZ,
      onProgress
    );
    self.postMessage({ type: "result", jobId: msg.jobId, output }, [output.buffer]);
  } catch (err) {
    self.postMessage({ type: "error", jobId: msg.jobId, error: String(err) });
  }
};
