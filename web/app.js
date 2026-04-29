import * as THREE from "./vendor/three.module.js";
import { OrbitControls } from "./vendor/OrbitControls.js";
import { STLLoader } from "./vendor/STLLoader.js";

const fileInput = document.getElementById("fileInput");
const maxLengthInput = document.getElementById("maxLength");
const angleAxisSelect = document.getElementById("angleAxis");
const radiusAxisSelect = document.getElementById("radiusAxis");
const originXInput = document.getElementById("originX");
const originYInput = document.getElementById("originY");
const originZInput = document.getElementById("originZ");
const wrapBtn = document.getElementById("wrapBtn");
const cancelBtn = document.getElementById("cancelBtn");
const downloadBtn = document.getElementById("downloadBtn");
const showOriginalRadio = document.getElementById("showOriginal");
const showWrappedRadio = document.getElementById("showWrapped");
const statusEl = document.getElementById("status");
const viewerEl = document.getElementById("viewer");
const workingRowEl = document.getElementById("workingRow");
const elapsedEl = document.getElementById("elapsed");
const progressPctEl = document.getElementById("progressPct");

let workerReady = false;
let worker = null;
let wrapping = false;
let activeJobId = 0;
let wrapStartMs = 0;
let elapsedTimer = null;
let inputFileName = "";
let originalBytes = null;
let wrappedBytes = null;

let scene;
let camera;
let renderer;
let controls;
let loader;
let originalMesh = null;
let wrappedMesh = null;

const originOffset = new THREE.Vector3(0, 0, 0);
let axisGroup = null;
let axisPickables = [];
let axisLength = 10;
const raycaster = new THREE.Raycaster();
const pointerNdc = new THREE.Vector2();
let dragAxisName = null;
const dragPlane = new THREE.Plane();
const dragStartPoint = new THREE.Vector3();
const dragStartOffset = new THREE.Vector3();
const dragAxisDirs = {
  x: new THREE.Vector3(1, 0, 0),
  y: new THREE.Vector3(0, 1, 0),
  z: new THREE.Vector3(0, 0, 1)
};

function setStatus(msg) {
  statusEl.classList.remove("error");
  statusEl.textContent = msg;
}

function setErrorStatus(msg) {
  statusEl.classList.add("error");
  statusEl.textContent = msg;
}

function setWorkingUi(isWorking) {
  workingRowEl.style.display = isWorking ? "flex" : "none";
  wrapBtn.disabled = isWorking;
  cancelBtn.disabled = !isWorking;
}

function startElapsedTimer() {
  wrapStartMs = performance.now();
  elapsedEl.textContent = "0.0s";
  progressPctEl.textContent = "0.0%";
  elapsedTimer = window.setInterval(() => {
    const elapsedSec = (performance.now() - wrapStartMs) / 1000;
    elapsedEl.textContent = `${elapsedSec.toFixed(1)}s`;
  }, 100);
}

function stopElapsedTimer() {
  if (elapsedTimer !== null) {
    window.clearInterval(elapsedTimer);
    elapsedTimer = null;
  }
}

function setProgress(done, total) {
  if (!Number.isFinite(done) || !Number.isFinite(total) || total <= 0) {
    return;
  }
  const pct = (done / total) * 100;
  progressPctEl.textContent = `${pct.toFixed(1)}%`;
}

function defaultOutputName(name) {
  if (name.toLowerCase().endsWith(".stl")) {
    return `${name.slice(0, -4)}.wrap.stl`;
  }
  return `${name}.wrap.stl`;
}

function clearMesh(mesh) {
  if (!mesh) return;
  scene.remove(mesh);
  mesh.geometry.dispose();
  mesh.material.dispose();
}

function updateOriginInputs() {
  originXInput.value = originOffset.x.toFixed(3);
  originYInput.value = originOffset.y.toFixed(3);
  originZInput.value = originOffset.z.toFixed(3);
}

function applyOriginOffsetToOriginal() {
  if (axisGroup) {
    axisGroup.position.set(originOffset.x, originOffset.y, originOffset.z);
  }
}

function updateViewMode() {
  const showWrapped = showWrappedRadio.checked && wrappedMesh;
  if (originalMesh) originalMesh.visible = !showWrapped;
  if (wrappedMesh) wrappedMesh.visible = !!showWrapped;
  if (axisGroup) {
    axisGroup.visible = !!originalMesh && !showWrapped;
  }
}

function invalidateWrappedMesh() {
  wrappedBytes = null;
  downloadBtn.disabled = true;
  clearMesh(wrappedMesh);
  wrappedMesh = null;
  showOriginalRadio.checked = true;
  updateViewMode();
}

function setOriginOffset(x, y, z, invalidateWrapped = true) {
  originOffset.set(x, y, z);
  updateOriginInputs();
  applyOriginOffsetToOriginal();
  if (invalidateWrapped) {
    invalidateWrappedMesh();
  }
}

function fitCameraToObject(object) {
  const box = new THREE.Box3().setFromObject(object);
  const size = box.getSize(new THREE.Vector3());
  const center = box.getCenter(new THREE.Vector3());
  const maxSize = Math.max(size.x, size.y, size.z, 1e-6);
  const fov = camera.fov * (Math.PI / 180.0);
  let cameraZ = Math.abs((maxSize / 2) / Math.tan(fov / 2));
  cameraZ *= 1.6;
  camera.position.set(center.x, center.y, center.z + cameraZ);
  camera.near = Math.max(cameraZ / 1000, 0.001);
  camera.far = cameraZ * 100;
  camera.updateProjectionMatrix();
  controls.target.copy(center);
  controls.update();
}

function buildMeshFromStlBytes(bytes, color) {
  const geometry = loader.parse(bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength));
  geometry.computeVertexNormals();
  const material = new THREE.MeshStandardMaterial({
    color,
    metalness: 0.1,
    roughness: 0.8
  });
  return new THREE.Mesh(geometry, material);
}

function makeAxisMesh(axisName, color, axisVector) {
  const radius = Math.max(axisLength * 0.015, 0.25);
  const geometry = new THREE.CylinderGeometry(radius, radius, axisLength, 12);
  const material = new THREE.MeshBasicMaterial({
    color,
    depthTest: false,
    depthWrite: false
  });
  const mesh = new THREE.Mesh(geometry, material);
  const mid = axisVector.clone().multiplyScalar(0.5);
  mesh.position.copy(mid);
  if (axisName === "x") {
    mesh.rotation.z = -Math.PI / 2;
  } else if (axisName === "z") {
    mesh.rotation.x = Math.PI / 2;
  }
  mesh.renderOrder = 9999;
  mesh.userData.axis = axisName;
  return mesh;
}

function buildAxisGizmo(size) {
  if (axisGroup) {
    scene.remove(axisGroup);
  }
  axisLength = Math.max(size, 1);
  axisGroup = new THREE.Group();
  axisGroup.add(makeAxisMesh("x", 0xff4444, new THREE.Vector3(axisLength, 0, 0)));
  axisGroup.add(makeAxisMesh("y", 0x44cc44, new THREE.Vector3(0, axisLength, 0)));
  axisGroup.add(makeAxisMesh("z", 0x4488ff, new THREE.Vector3(0, 0, axisLength)));
  const originDot = new THREE.Mesh(
    new THREE.SphereGeometry(Math.max(axisLength * 0.03, 0.4), 16, 16),
    new THREE.MeshBasicMaterial({ color: 0x111111, depthTest: false, depthWrite: false })
  );
  originDot.renderOrder = 9999;
  axisGroup.add(originDot);
  axisPickables = axisGroup.children;
  scene.add(axisGroup);
  applyOriginOffsetToOriginal();
  updateViewMode();
}

function setPointerFromEvent(event) {
  const rect = renderer.domElement.getBoundingClientRect();
  pointerNdc.x = ((event.clientX - rect.left) / rect.width) * 2 - 1;
  pointerNdc.y = -((event.clientY - rect.top) / rect.height) * 2 + 1;
}

function onPointerDown(event) {
  if (!axisGroup || !axisGroup.visible || wrapping) return;
  setPointerFromEvent(event);
  raycaster.setFromCamera(pointerNdc, camera);
  const hits = raycaster.intersectObjects(axisPickables, false);
  if (hits.length === 0) return;
  dragAxisName = hits[0].object.userData.axis;
  if (!dragAxisName) return;
  dragStartOffset.copy(originOffset);
  const camDir = camera.getWorldDirection(new THREE.Vector3()).normalize();
  dragPlane.setFromNormalAndCoplanarPoint(camDir, originOffset.clone());
  if (!raycaster.ray.intersectPlane(dragPlane, dragStartPoint)) {
    dragAxisName = null;
    return;
  }
  controls.enabled = false;
  event.preventDefault();
}

function onPointerMove(event) {
  if (!dragAxisName) return;
  setPointerFromEvent(event);
  raycaster.setFromCamera(pointerNdc, camera);
  const p = new THREE.Vector3();
  if (!raycaster.ray.intersectPlane(dragPlane, p)) return;
  const axisDir = dragAxisDirs[dragAxisName];
  const delta = p.clone().sub(dragStartPoint);
  const amount = delta.dot(axisDir);
  const next = dragStartOffset.clone().add(axisDir.clone().multiplyScalar(amount));
  setOriginOffset(next.x, next.y, next.z, true);
}

function onPointerUp() {
  if (!dragAxisName) return;
  dragAxisName = null;
  controls.enabled = true;
}

async function loadSelectedFileIfNeeded() {
  if (originalBytes) return true;
  const file = fileInput.files[0];
  if (!file) return false;
  inputFileName = file.name;
  wrappedBytes = null;
  downloadBtn.disabled = true;
  showOriginalRadio.checked = true;

  const arrayBuffer = await file.arrayBuffer();
  originalBytes = new Uint8Array(arrayBuffer);

  clearMesh(originalMesh);
  clearMesh(wrappedMesh);
  wrappedMesh = null;

  originalMesh = buildMeshFromStlBytes(originalBytes, 0x3b82f6);
  scene.add(originalMesh);
  const size = new THREE.Box3().setFromObject(originalMesh).getSize(new THREE.Vector3());
  buildAxisGizmo(Math.max(size.x, size.y, size.z) * 0.6 || 10);
  fitCameraToObject(originalMesh);
  updateViewMode();
  return true;
}

async function handleWrap() {
  if (!workerReady) {
    setStatus("WASM worker is not ready yet.");
    return;
  }
  if (!originalBytes) {
    try {
      const ok = await loadSelectedFileIfNeeded();
      if (!ok) {
        setErrorStatus("Please choose an STL file first.");
        return;
      }
    } catch (err) {
      setErrorStatus(`Failed to parse STL: ${String(err)}`);
      return;
    }
  }
  const maxLength = Number(maxLengthInput.value);
  if (!Number.isFinite(maxLength) || maxLength <= 0) {
    setErrorStatus("Max triangle side length must be > 0.");
    return;
  }
  const angleAxis = angleAxisSelect.value;
  const radiusAxis = radiusAxisSelect.value;
  if (angleAxis === radiusAxis) {
    setErrorStatus("Angle axis and radius axis must be different.");
    return;
  }

  try {
    wrapping = true;
    setWorkingUi(true);
    startElapsedTimer();
    setStatus("Wrapping STL...");
    activeJobId += 1;
    const jobId = activeJobId;
    const inputCopy = originalBytes.slice();
    worker.postMessage(
      {
        type: "wrap",
        jobId,
        input: inputCopy,
        maxLength,
        angleAxis,
        radiusAxis,
        originX: originOffset.x,
        originY: originOffset.y,
        originZ: originOffset.z
      },
      [inputCopy.buffer]
    );
  } catch (err) {
    wrapping = false;
    stopElapsedTimer();
    setWorkingUi(false);
    setErrorStatus(`Wrap failed: ${String(err)}`);
  }
}

function cancelWrap() {
  if (!wrapping) return;
  const elapsedSec = (performance.now() - wrapStartMs) / 1000;
  wrapping = false;
  stopElapsedTimer();
  setWorkingUi(false);
  setStatus(`Wrap cancelled after ${elapsedSec.toFixed(2)}s.`);
  if (worker) {
    worker.terminate();
    worker = null;
  }
  workerReady = false;
  createWorker();
}

function handleDownload() {
  if (!wrappedBytes) return;
  const blob = new Blob([wrappedBytes], { type: "model/stl" });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = defaultOutputName(inputFileName || "output");
  a.click();
  URL.revokeObjectURL(url);
}

function initViewer() {
  scene = new THREE.Scene();
  scene.background = new THREE.Color(0xf7f7f7);

  camera = new THREE.PerspectiveCamera(60, 1, 0.01, 10000);
  camera.position.set(0, 0, 100);

  renderer = new THREE.WebGLRenderer({ antialias: true });
  renderer.setPixelRatio(window.devicePixelRatio || 1);
  renderer.outputColorSpace = THREE.SRGBColorSpace;
  renderer.toneMapping = THREE.ACESFilmicToneMapping;
  renderer.toneMappingExposure = 1.0;
  viewerEl.appendChild(renderer.domElement);

  controls = new OrbitControls(camera, renderer.domElement);
  controls.enableDamping = false;

  const ambient = new THREE.AmbientLight(0xffffff, 0.25);
  scene.add(ambient);
  const hemi = new THREE.HemisphereLight(0xf0f6ff, 0x404040, 0.7);
  scene.add(hemi);
  const key = new THREE.DirectionalLight(0xffffff, 1.0);
  key.position.set(2.0, 3.0, 2.0);
  scene.add(key);
  const fill = new THREE.DirectionalLight(0xdde7ff, 0.55);
  fill.position.set(-2.5, 1.5, 1.0);
  scene.add(fill);
  const rim = new THREE.DirectionalLight(0xffffff, 0.35);
  rim.position.set(0.0, -2.0, -2.5);
  scene.add(rim);

  loader = new STLLoader();
  renderer.domElement.addEventListener("pointerdown", onPointerDown);
  renderer.domElement.addEventListener("pointermove", onPointerMove);
  window.addEventListener("pointerup", onPointerUp);

  function resize() {
    const w = viewerEl.clientWidth;
    const h = viewerEl.clientHeight;
    renderer.setSize(w, h);
    camera.aspect = w / h;
    camera.updateProjectionMatrix();
  }
  window.addEventListener("resize", resize);
  resize();

  function animate() {
    requestAnimationFrame(animate);
    controls.update();
    renderer.render(scene, camera);
  }
  animate();
}

fileInput.addEventListener("change", async () => {
  originalBytes = null;
  try {
    const ok = await loadSelectedFileIfNeeded();
    if (ok) {
      setStatus("Loaded original STL. Drag axis lines to move origin, then click Wrap STL.");
    } else {
      setStatus("Choose an STL file.");
    }
  } catch (err) {
    setErrorStatus(`Failed to parse STL: ${String(err)}`);
  }
});

function createWorker() {
  worker = new Worker(new URL("./wrap-worker.js", import.meta.url), { type: "module" });
  worker.onmessage = (event) => {
    const msg = event.data;
    if (msg.type === "ready") {
      workerReady = true;
      if (!wrapping) {
        setStatus("WASM worker loaded. Choose an STL file.");
      }
      return;
    }
    if (msg.type === "progress") {
      if (msg.jobId !== activeJobId) return;
      setProgress(Number(msg.done), Number(msg.total));
      return;
    }
    if (msg.type === "result") {
      if (msg.jobId !== activeJobId) return;
      wrapping = false;
      stopElapsedTimer();
      setWorkingUi(false);
      const elapsedSec = (performance.now() - wrapStartMs) / 1000;
      wrappedBytes = new Uint8Array(msg.output);
      clearMesh(wrappedMesh);
      wrappedMesh = buildMeshFromStlBytes(wrappedBytes, 0xff8c00);
      scene.add(wrappedMesh);
      showWrappedRadio.checked = true;
      updateViewMode();
      fitCameraToObject(wrappedMesh);
      downloadBtn.disabled = false;
      setStatus(`Wrapped STL ready. Toggle view or download.\nTotal wrap time: ${elapsedSec.toFixed(2)}s`);
      return;
    }
    if (msg.type === "error") {
      if (msg.jobId !== activeJobId) return;
      wrapping = false;
      stopElapsedTimer();
      setWorkingUi(false);
      setErrorStatus(`Wrap failed: ${msg.error}`);
    }
  };
  worker.onerror = (event) => {
    wrapping = false;
    stopElapsedTimer();
    setWorkingUi(false);
    workerReady = false;
    setErrorStatus(`Worker error: ${event.message}`);
  };
}

wrapBtn.addEventListener("click", handleWrap);
cancelBtn.addEventListener("click", cancelWrap);
downloadBtn.addEventListener("click", handleDownload);
showOriginalRadio.addEventListener("change", updateViewMode);
showWrappedRadio.addEventListener("change", updateViewMode);
originXInput.addEventListener("change", () => {
  setOriginOffset(Number(originXInput.value) || 0, originOffset.y, originOffset.z, true);
});
originYInput.addEventListener("change", () => {
  setOriginOffset(originOffset.x, Number(originYInput.value) || 0, originOffset.z, true);
});
originZInput.addEventListener("change", () => {
  setOriginOffset(originOffset.x, originOffset.y, Number(originZInput.value) || 0, true);
});

async function main() {
  initViewer();
  // Some browsers restore file input UI state across reloads; clear it so the
  // displayed selected-file state always matches app state after refresh.
  fileInput.value = "";
  updateOriginInputs();
  setWorkingUi(false);
  setStatus("Loading WASM worker...");
  createWorker();
}

main().catch((err) => {
  setErrorStatus(`Startup failed: ${String(err)}`);
});
