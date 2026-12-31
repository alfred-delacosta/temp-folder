const THEME_KEY = "temp-folder-theme";
const VIEW_TITLES = {
  upload: "Upload",
  explorer: "Explorer",
  settings: "Settings",
};

const state = {
  files: [],
  deleteMode: "trash",
  timerEnabled: true,
  tempDir: "",
  highlightPaths: [],
};

const loginScreen = document.getElementById("login-screen");
const appShell = document.getElementById("app-shell");
const fileList = document.getElementById("file-list");
const fileEmpty = document.getElementById("file-empty");
const uploadStatus = document.getElementById("upload-status");
const settingsStatus = document.getElementById("settings-status");
const explorerStatus = document.getElementById("explorer-status");
const confirmDialog = document.getElementById("confirm-dialog");
const themeToggle = document.getElementById("theme-toggle");
const themeColorMeta = document.querySelector('meta[name="theme-color"]');
const loginPassword = document.getElementById("login-password");
const loginError = document.getElementById("login-error");

let appShown = false;
let folderDialogOpener = null;
let confirmDialogOpener = null;

document.getElementById("copyright").textContent =
  `Copyright (c) ${new Date().getFullYear()} Advanced Software and AI Solutions LLC`;

function storedTheme() {
  try {
    const value = localStorage.getItem(THEME_KEY);
    return value === "light" || value === "dark" ? value : null;
  } catch {
    return null;
  }
}

function systemTheme() {
  return window.matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}

function resolvedTheme() {
  return storedTheme() || systemTheme();
}

function applyTheme(theme) {
  const dark = theme === "dark";
  document.documentElement.dataset.theme = theme;
  document.documentElement.classList.toggle("wa-dark", dark);
  document.documentElement.style.colorScheme = theme;
  if (themeColorMeta) {
    themeColorMeta.setAttribute("content", dark ? "#0b1110" : "#f4fcfb");
  }
  themeToggle.setAttribute("aria-pressed", dark ? "true" : "false");
  themeToggle.setAttribute("aria-label", dark ? "Switch to light theme" : "Switch to dark theme");
  themeToggle.textContent = dark ? "Light" : "Dark";
}

function currentView() {
  const hash = location.hash.replace("#/", "") || "explorer";
  return ["upload", "explorer", "settings"].includes(hash) ? hash : "explorer";
}

function showView(options = {}) {
  const view = currentView();
  for (const name of ["upload", "explorer", "settings"]) {
    document.getElementById(`view-${name}`).hidden = name !== view;
  }
  document.querySelectorAll("[data-nav]").forEach((link) => {
    if (link.dataset.nav === view) {
      link.setAttribute("aria-current", "page");
    } else {
      link.removeAttribute("aria-current");
    }
  });
  document.title = `${VIEW_TITLES[view]} · Temp Folder`;
  if (options.focusHeading && appShown) {
    document.getElementById(`${view}-title`)?.focus();
  }
}

function formatSize(bytes) {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function formatCountdown(file) {
  if (!state.timerEnabled || file.expires_at == null) return "No timer";
  const remaining = file.expires_at - Math.floor(Date.now() / 1000);
  if (remaining <= 0) return "Due now";
  const days = Math.floor(remaining / 86400);
  const hours = Math.floor((remaining % 86400) / 3600);
  const minutes = Math.floor((remaining % 3600) / 60);
  const seconds = remaining % 60;
  if (days > 0) return `${days}d ${hours}h ${minutes}m`;
  if (hours > 0) return `${hours}h ${minutes}m ${seconds}s`;
  return `${minutes}m ${seconds}s`;
}

function countdownClass(file) {
  if (!state.timerEnabled || file.expires_at == null) return "countdown";
  const remaining = file.expires_at - Math.floor(Date.now() / 1000);
  if (remaining <= 0) return "countdown expired";
  if (remaining < 3600) return "countdown soon";
  return "countdown";
}

function setExplorerStatus(message) {
  explorerStatus.textContent = message || "";
}

function renderFiles() {
  fileList.innerHTML = "";
  fileEmpty.hidden = state.files.length > 0;
  for (const file of state.files) {
    const item = document.createElement("li");
    item.className = state.highlightPaths.includes(file.path) ? "file-card highlight" : "file-card";
    item.dataset.path = file.path;
    item.innerHTML = `
      <div>
        <p class="file-name"></p>
        <p class="file-meta"></p>
        <p class="${countdownClass(file)}" data-countdown="${file.path}"></p>
      </div>
      <div class="file-actions">
        <button type="button" data-action="open">Open</button>
        <button type="button" data-action="reveal">Open in folder</button>
        <a data-action="download">Download</a>
        <button type="button" data-action="delete">Delete</button>
      </div>
    `;
    item.querySelector(".file-name").textContent = file.path;
    item.querySelector(".file-meta").textContent =
      `${formatSize(file.size)} · entered ${new Date(file.entered_at * 1000).toLocaleString()}`;
    item.querySelector("[data-countdown]").textContent = formatCountdown(file);
    const download = item.querySelector("[data-action='download']");
    download.href = `/api/files/download?path=${encodeURIComponent(file.path)}`;
    download.setAttribute("aria-label", `Download ${file.path}`);
    item.querySelector("[data-action='open']").setAttribute("aria-label", `Open ${file.path}`);
    item.querySelector("[data-action='reveal']").setAttribute("aria-label", `Open ${file.path} in folder`);
    item.querySelector("[data-action='delete']").setAttribute("aria-label", `Delete ${file.path}`);
    item.querySelector("[data-action='open']").addEventListener("click", () => postPath("/api/files/open", file.path));
    item.querySelector("[data-action='reveal']").addEventListener("click", () => postPath("/api/files/reveal", file.path));
    item.querySelector("[data-action='delete']").addEventListener("click", () => deleteFile(file.path));
    fileList.append(item);
  }
}

function tickCountdowns() {
  document.querySelectorAll("[data-countdown]").forEach((node) => {
    const file = state.files.find((entry) => entry.path === node.dataset.countdown);
    if (!file) return;
    node.className = countdownClass(file);
    node.textContent = formatCountdown(file);
  });
}

async function api(path, options = {}) {
  const response = await fetch(path, {
    credentials: "same-origin",
    headers: options.body && !(options.body instanceof FormData)
      ? { "Content-Type": "application/json", ...(options.headers || {}) }
      : options.headers,
    ...options,
  });
  if (response.status === 401) {
    showLogin();
    throw new Error("password required");
  }
  return response;
}

async function loadFiles() {
  const response = await api("/api/files");
  const payload = await response.json();
  state.files = payload.files || [];
  state.deleteMode = payload.delete_mode;
  state.timerEnabled = payload.timer_enabled;
  renderFiles();
}

async function loadSettings() {
  const response = await api("/api/settings");
  const payload = await response.json();
  document.getElementById("timer-enabled").checked = payload.timer_enabled;
  const seconds = payload.timer_seconds || 86400;
  if (seconds % 86400 === 0) {
    document.getElementById("timer-unit").value = "86400";
    document.getElementById("timer-amount").value = String(seconds / 86400);
  } else if (seconds % 3600 === 0) {
    document.getElementById("timer-unit").value = "3600";
    document.getElementById("timer-amount").value = String(seconds / 3600);
  } else {
    document.getElementById("timer-unit").value = "60";
    document.getElementById("timer-amount").value = String(Math.max(1, Math.round(seconds / 60)));
  }
  document.querySelector(`input[name="delete-mode"][value="${payload.delete_mode}"]`).checked = true;
  document.getElementById("meta-host").textContent = payload.host;
  document.getElementById("meta-port").textContent = String(payload.port);
  document.getElementById("meta-folder").textContent = payload.temp_dir;
  state.tempDir = payload.temp_dir;
}

async function postPath(url, path) {
  const response = await api(url, { method: "POST", body: JSON.stringify({ path }) });
  const payload = await response.json();
  if (!payload.ok) {
    setExplorerStatus(payload.message || "The action could not be completed.");
    return;
  }
  setExplorerStatus("");
}

async function deleteFile(path) {
  if (state.deleteMode === "permanent") {
    const confirmed = await askPermanentDelete();
    if (!confirmed) return;
  }
  await postPath("/api/files/delete", path);
  await loadFiles();
}

function askPermanentDelete() {
  return new Promise((resolve) => {
    confirmDialogOpener = document.activeElement;
    confirmDialog.returnValue = "cancel";
    confirmDialog.showModal();
    confirmDialog.addEventListener("close", () => {
      const opener = confirmDialogOpener;
      confirmDialogOpener = null;
      if (opener && typeof opener.focus === "function") opener.focus();
      resolve(confirmDialog.returnValue === "confirm");
    }, { once: true });
  });
}

const uploadProgress = document.getElementById("upload-progress");
const uploadProgressBar = document.getElementById("upload-progressbar");
const uploadProgressFill = document.getElementById("upload-progress-fill");

function setUploadProgress(percent, message, indeterminate = false) {
  uploadProgress.hidden = false;
  uploadProgressBar.classList.toggle("indeterminate", indeterminate);
  const value = Math.max(0, Math.min(100, Math.round(percent)));
  uploadProgressBar.setAttribute("aria-valuenow", String(value));
  uploadProgressFill.style.width = indeterminate ? "40%" : `${value}%`;
  uploadStatus.textContent = message;
}

function uploadWithProgress(formData) {
  return new Promise((resolve, reject) => {
    const xhr = new XMLHttpRequest();
    xhr.open("POST", "/api/upload");
    xhr.withCredentials = true;
    xhr.upload.addEventListener("progress", (event) => {
      if (event.lengthComputable) {
        setUploadProgress((event.loaded / event.total) * 100, `Uploading ${Math.round((event.loaded / event.total) * 100)}%`);
      } else {
        setUploadProgress(0, "Uploading...", true);
      }
    });
    xhr.addEventListener("load", () => {
      if (xhr.status === 401) {
        showLogin();
        reject(new Error("password required"));
        return;
      }
      resolve({
        ok: xhr.status >= 200 && xhr.status < 300,
        payload: parseUploadPayload(xhr.responseText, xhr.status),
      });
    });
    xhr.addEventListener("error", () => {
      fetch("/api/session", { credentials: "same-origin" })
        .then((res) => {
          if (res.ok) {
            reject(new Error("Upload was interrupted. Try again, or use a file under 4 GB."));
          } else {
            reject(new Error("Could not reach the server. Start Temp Folder and reload this page."));
          }
        })
        .catch(() => {
          reject(new Error("Could not reach the server. Start Temp Folder and reload this page."));
        });
    });
    xhr.addEventListener("abort", () => reject(new Error("Upload was cancelled.")));
    xhr.send(formData);
  });
}

async function uploadFiles(fileListLike) {
  const files = Array.from(fileListLike || []);
  if (!files.length) return;
  const maxUploadBytes = 4 * 1024 * 1024 * 1024;
  const tooLarge = files.find((file) => file.size > maxUploadBytes);
  if (tooLarge) {
    setUploadProgress(0, `${tooLarge.name} is larger than 4 GB.`);
    return;
  }
  const body = new FormData();
  files.forEach((file) => body.append("files", file, file.name));
  setUploadProgress(0, `Uploading ${files.length} file${files.length === 1 ? "" : "s"}...`);
  const { ok, payload } = await uploadWithProgress(body);
  if (ok && payload.ok) {
    setUploadProgress(100, "Upload complete.");
    state.highlightPaths = payload.saved || [];
    await loadFiles();
    location.hash = "#/explorer";
    showView({ focusHeading: true });
    const highlighted = fileList.querySelector(".file-card.highlight");
    if (highlighted) highlighted.scrollIntoView({ block: "nearest", behavior: "smooth" });
    window.setTimeout(() => {
      state.highlightPaths = [];
      document.querySelectorAll(".file-card.highlight").forEach((card) => card.classList.remove("highlight"));
    }, 4000);
    uploadProgress.hidden = true;
  } else {
    setUploadProgress(0, payload.message || "Upload failed.");
  }
}

function parseUploadPayload(text, status) {
  const raw = (text || "").trim();
  if (!raw) {
    return { ok: false, message: status ? `Upload failed (${status}).` : "Upload failed." };
  }
  try {
    return JSON.parse(raw);
  } catch {
    return { ok: false, message: raw };
  }
}

function setLoginError(message) {
  loginError.hidden = !message;
  loginError.textContent = message || "";
  if (message) {
    loginPassword.setAttribute("aria-invalid", "true");
  } else {
    loginPassword.removeAttribute("aria-invalid");
  }
}

function setLoginMode(mode) {
  const title = document.getElementById("login-title");
  const copy = document.getElementById("login-copy");
  const fields = document.getElementById("login-fields");
  const unreachable = mode === "unreachable";
  title.textContent = unreachable ? "Can't reach the server" : "Sign in";
  copy.textContent = unreachable
    ? "Start Temp Folder, then reload this page. If the port changed, open the address printed in the terminal."
    : "This folder is protected. Enter the password to continue.";
  fields.hidden = unreachable;
  setLoginError(
    unreachable
      ? "The app is open, but uploads and file actions cannot run until the server is reachable."
      : ""
  );
  document.title = unreachable ? "Server unavailable · Temp Folder" : "Sign in · Temp Folder";
}

function showLogin() {
  appShown = false;
  setLoginMode("auth");
  loginScreen.hidden = false;
  appShell.hidden = true;
}

function showUnreachable() {
  appShown = false;
  setLoginMode("unreachable");
  loginScreen.hidden = false;
  appShell.hidden = true;
}

function showApp() {
  loginScreen.hidden = true;
  appShell.hidden = false;
  appShown = true;
  showView();
}

async function boot() {
  let session;
  try {
    const response = await fetch("/api/session", { credentials: "same-origin" });
    if (!response.ok) {
      throw new Error("session unavailable");
    }
    session = await response.json();
  } catch {
    showUnreachable();
    return;
  }
  if (session.auth_required && !session.authenticated) {
    showLogin();
    return;
  }
  showApp();
  await Promise.all([loadFiles(), loadSettings()]);
  connectEvents();
}

function connectEvents() {
  const source = new EventSource("/api/events");
  source.addEventListener("files", () => loadFiles().catch(() => {}));
  source.addEventListener("settings", () => {
    loadSettings().catch(() => {});
    loadFiles().catch(() => {});
  });
}

document.getElementById("login-form").addEventListener("submit", async (event) => {
  event.preventDefault();
  const password = loginPassword.value;
  const response = await fetch("/api/login", {
    method: "POST",
    credentials: "same-origin",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ password }),
  });
  if (!response.ok) {
    setLoginError("That password did not match.");
    loginPassword.focus();
    return;
  }
  setLoginError("");
  await boot();
});

document.getElementById("settings-form").addEventListener("submit", async (event) => {
  event.preventDefault();
  const amountInput = document.getElementById("timer-amount");
  const amount = Number(amountInput.value);
  const unit = Number(document.getElementById("timer-unit").value);
  if (!Number.isFinite(amount) || amount < 1) {
    settingsStatus.textContent = "Enter a timer length of at least 1.";
    amountInput.setAttribute("aria-invalid", "true");
    amountInput.focus();
    return;
  }
  amountInput.removeAttribute("aria-invalid");
  const body = {
    timer_enabled: document.getElementById("timer-enabled").checked,
    timer_seconds: Math.max(1, Math.round(amount * unit)),
    delete_mode: document.querySelector("input[name='delete-mode']:checked").value,
    password: document.getElementById("settings-password").value,
    clear_password: document.getElementById("clear-password").checked,
    temp_dir: state.tempDir,
  };
  const response = await api("/api/settings", { method: "PUT", body: JSON.stringify(body) });
  const payload = await response.json();
  settingsStatus.textContent = payload.timer_seconds ? "Settings saved." : (payload.message || "Could not save settings.");
  document.getElementById("settings-password").value = "";
  document.getElementById("clear-password").checked = false;
  if (payload.temp_dir) {
    state.tempDir = payload.temp_dir;
    document.getElementById("meta-folder").textContent = payload.temp_dir;
  }
  await loadFiles();
});

const folderDialog = document.getElementById("folder-dialog");
const folderList = document.getElementById("folder-list");
const folderCurrent = document.getElementById("folder-current");
const folderStatus = document.getElementById("folder-status");
let browsePath = "";

async function loadFolderListing(path) {
  const query = path ? `?path=${encodeURIComponent(path)}` : "";
  const response = await api(`/api/folders${query}`);
  const payload = await response.json();
  if (!response.ok) {
    folderStatus.textContent = payload.message || "Could not open that folder.";
    return;
  }
  browsePath = payload.path || "";
  folderCurrent.textContent = browsePath || "Choose a drive or root folder";
  folderList.innerHTML = "";
  folderStatus.textContent = payload.entries.length ? "" : "No folders here.";
  for (const entry of payload.entries) {
    const item = document.createElement("li");
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = entry.name;
    button.setAttribute("aria-label", `Open folder ${entry.name}`);
    button.addEventListener("click", () => loadFolderListing(entry.path).catch((err) => {
      folderStatus.textContent = err.message;
    }));
    item.append(button);
    folderList.append(item);
  }
  document.getElementById("folder-select").disabled = !browsePath;
}

document.getElementById("browse-folder").addEventListener("click", async () => {
  folderDialogOpener = document.activeElement;
  folderStatus.textContent = "";
  folderDialog.showModal();
  await loadFolderListing(state.tempDir || "");
});

folderDialog.addEventListener("close", () => {
  const opener = folderDialogOpener;
  folderDialogOpener = null;
  if (opener && typeof opener.focus === "function") opener.focus();
});

document.getElementById("folder-up").addEventListener("click", async () => {
  if (!browsePath) return;
  const response = await api(`/api/folders?path=${encodeURIComponent(browsePath)}`);
  const payload = await response.json();
  await loadFolderListing(payload.parent || "");
});

document.getElementById("folder-roots").addEventListener("click", () => {
  loadFolderListing("").catch((err) => {
    folderStatus.textContent = err.message;
  });
});

document.getElementById("folder-select").addEventListener("click", () => {
  if (!browsePath) return;
  state.tempDir = browsePath;
  document.getElementById("meta-folder").textContent = browsePath;
  folderDialog.close();
  settingsStatus.textContent = "Folder selected. Save settings to apply it.";
});

const dropzone = document.getElementById("dropzone");
const fileInput = document.getElementById("file-input");
dropzone.addEventListener("dragover", (event) => {
  event.preventDefault();
  dropzone.classList.add("dragover");
});
dropzone.addEventListener("dragleave", () => dropzone.classList.remove("dragover"));
dropzone.addEventListener("drop", (event) => {
  event.preventDefault();
  dropzone.classList.remove("dragover");
  uploadFiles(event.dataTransfer.files).catch((err) => {
    setUploadProgress(0, err.message);
  });
});
fileInput.addEventListener("change", () => {
  uploadFiles(fileInput.files).catch((err) => {
    setUploadProgress(0, err.message);
  });
  fileInput.value = "";
});

themeToggle.addEventListener("click", () => {
  const next = resolvedTheme() === "dark" ? "light" : "dark";
  try {
    localStorage.setItem(THEME_KEY, next);
  } catch {
    // Ignore storage failures and still apply the theme for this visit.
  }
  applyTheme(next);
});

window.matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => {
  if (!storedTheme()) applyTheme(systemTheme());
});

document.querySelector(".skip-link").addEventListener("click", (event) => {
  event.preventDefault();
  if (!loginScreen.hidden) {
    const loginTarget = document.getElementById("login-fields").hidden
      ? document.getElementById("login-title")
      : loginPassword;
    loginTarget.focus();
    return;
  }
  document.getElementById("main").focus();
});

applyTheme(resolvedTheme());

if (!location.hash) location.hash = "#/explorer";
window.addEventListener("hashchange", () => showView({ focusHeading: true }));
setInterval(tickCountdowns, 1000);
boot().catch(() => showUnreachable());

if ("serviceWorker" in navigator) {
  window.addEventListener("load", () => {
    navigator.serviceWorker.register("/sw.js").catch(() => {});
  });
}
