import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";

interface AppInfo {
  version: string;
  portable: boolean;
  data_dir: string;
  bin_dir: string;
  dependencies_ready: boolean;
}

interface GeneralConfig {
  current_preset: number;
  current_quality: number;
  path: string;
  global_args: string;
  update_ytdlp: boolean;
  max_concurrent: number;
  no_playlist_single: boolean;
}

interface AppConfig {
  general: GeneralConfig;
  presets: Record<string, string>;
}

interface DepStatusPayload {
  state: "checking" | "downloading" | "updating" | "ready" | "warning";
  message: string;
  missing: string[];
}

interface PlaylistEntry {
  index: number;
  id: string;
  title: string;
  duration: string;
  url: string;
}

interface PlaylistInfo {
  title: string;
  entries: PlaylistEntry[];
}

interface DownloadProgressEvent {
  id: number;
  status: string;
  size: string;
  progress: string;
  speed: string;
  eta: string;
  title: string;
  error: string | null;
}

interface QueueItem {
  id: number;
  link: string;
  title: string;
  path: string;
  preset: string;
  quality: string;
  isSingleTab: boolean;
  size: string;
  progress: string;
  percentNum: number;
  status: "Queued" | "Downloading" | "Processing" | "Converting" | "Finished" | "ERROR" | "Cancelled";
  speed: string;
  eta: string;
  error: string | null;
}

const QUALITY_OPTIONS = [
  "Best",
  "4320p",
  "2160p",
  "1440p",
  "1080p",
  "720p",
  "480p",
  "360p",
  "240p",
  "144p",
];

let config: AppConfig;
let appInfo: AppInfo;
let nextId = 1;
const queue: QueueItem[] = [];
const activeIds = new Set<number>();
let depsReady = false;
let currentPlaylistEntries: PlaylistEntry[] = [];
const selectedPlaylistUrls = new Set<string>();

// DOM Elements
const versionBadge = document.getElementById("version-badge")!;
const modeBadge = document.getElementById("mode-badge")!;
const depStatusEl = document.getElementById("dep-status")!;
const depStatusText = document.getElementById("dep-status-text")!;
const folderLabel = document.getElementById("folder-label")!;
const quickUrlInput = document.getElementById("quick-url") as HTMLInputElement;

const statQueued = document.getElementById("stat-queued")!;
const statActive = document.getElementById("stat-active")!;
const statCompleted = document.getElementById("stat-completed")!;
const statSpeed = document.getElementById("stat-speed")!;

const singleUrlsInput = document.getElementById("single-urls") as HTMLTextAreaElement;
const playlistUrlInput = document.getElementById("playlist-url") as HTMLInputElement;
const btnFetchPlaylist = document.getElementById("btn-fetch-playlist") as HTMLButtonElement;
const playlistResultsCard = document.getElementById("playlist-results-card")!;
const playlistTitleEl = document.getElementById("playlist-title")!;
const playlistSubtitleEl = document.getElementById("playlist-subtitle")!;
const playlistFilterInput = document.getElementById("playlist-filter") as HTMLInputElement;
const playlistBody = document.getElementById("playlist-body")!;
const plMasterCheck = document.getElementById("pl-master-check") as HTMLInputElement;

const outputPathInput = document.getElementById("output-path") as HTMLInputElement;
const presetSelect = document.getElementById("preset-select") as HTMLSelectElement;
const qualitySelect = document.getElementById("quality-select") as HTMLSelectElement;
const btnStartAll = document.getElementById("btn-start-all") as HTMLButtonElement;
const btnStopAll = document.getElementById("btn-stop-all") as HTMLButtonElement;
const queueCountEl = document.getElementById("queue-count")!;
const queueBody = document.getElementById("queue-body")!;
const completedBody = document.getElementById("completed-body")!;
const doneCountPill = document.getElementById("done-count-pill")!;
const navDoneCount = document.getElementById("nav-done-count")!;

const setConcurrent = document.getElementById("set-concurrent") as HTMLInputElement;
const setGlobalArgs = document.getElementById("set-global-args") as HTMLInputElement;
const setUpdateYtdlp = document.getElementById("set-update-ytdlp") as HTMLInputElement;
const setNoPlaylist = document.getElementById("set-no-playlist") as HTMLInputElement;
const infoMode = document.getElementById("info-mode")!;
const infoDataDir = document.getElementById("info-data-dir")!;
const infoBinDir = document.getElementById("info-bin-dir")!;
const toastEl = document.getElementById("toast")!;

let toastTimer: number | undefined;
function showToast(msg: string) {
  toastEl.textContent = msg;
  toastEl.classList.remove("hidden");
  clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => toastEl.classList.add("hidden"), 2600);
}

function switchView(viewName: string) {
  document.querySelectorAll(".nav-item").forEach((btn) => {
    btn.classList.toggle("active", (btn as HTMLElement).dataset.view === viewName);
  });
  document.querySelectorAll(".view").forEach((sec) => {
    sec.classList.toggle("active", sec.id === `view-${viewName}`);
  });
}

function folderBaseName(fullPath: string): string {
  const parts = fullPath.replace(/[\\/]+$/, "").split(/[\\/]/);
  return parts[parts.length - 1] || fullPath;
}

function isAudioPreset(presetName: string): boolean {
  const args = config?.presets?.[presetName] || "";
  return args.includes("--extract-audio") || args.includes("-x");
}

function updateQualityState() {
  qualitySelect.disabled = isAudioPreset(presetSelect.value);
}

function setDepStatus(state: DepStatusPayload["state"], message: string) {
  depStatusEl.className = `status-pill status-${state}`;
  depStatusText.textContent = message;
  depsReady = state === "ready" || appInfo?.dependencies_ready;
  refreshStats();
}

function parseSpeedKiB(speedStr: string): number {
  const m = speedStr.match(/([\d.]+)\s*(KiB|MiB|GiB|KB|MB|GB)/i);
  if (!m) return 0;
  const val = parseFloat(m[1]);
  const unit = m[2].toUpperCase();
  if (unit.startsWith("G")) return val * 1024 * 1024;
  if (unit.startsWith("M")) return val * 1024;
  return val;
}

function formatTotalSpeed(kib: number): string {
  if (kib <= 0) return "Idle";
  if (kib >= 1024) return `${(kib / 1024).toFixed(1)} MB/s`;
  return `${Math.round(kib)} KB/s`;
}

function refreshStats() {
  const queuedCount = queue.filter((q) => q.status === "Queued").length;
  const activeCount = activeIds.size;
  const doneItems = queue.filter((q) => q.status === "Finished");

  let totalKiB = 0;
  for (const item of queue) {
    if (item.status === "Downloading") totalKiB += parseSpeedKiB(item.speed);
  }

  statQueued.textContent = String(queuedCount);
  statActive.textContent = String(activeCount);
  statCompleted.textContent = String(doneItems.length);
  statSpeed.textContent = activeCount > 0 ? formatTotalSpeed(totalKiB) : "Idle";

  btnStartAll.disabled = !depsReady || queuedCount === 0;
  btnStopAll.disabled = activeCount === 0;
  queueCountEl.textContent = String(queue.length);
  doneCountPill.textContent = String(doneItems.length);
  navDoneCount.textContent = String(doneItems.length);
  navDoneCount.classList.toggle("hidden", doneItems.length === 0);
}

function parsePercent(p: string): number {
  const num = parseFloat(p.replace("%", "").trim());
  return Number.isFinite(num) ? Math.max(0, Math.min(100, num)) : 0;
}

function statusTagClass(status: QueueItem["status"]): string {
  switch (status) {
    case "Downloading":
      return "tag-downloading";
    case "Processing":
      return "tag-processing";
    case "Converting":
      return "tag-converting";
    case "Finished":
      return "tag-finished";
    case "ERROR":
      return "tag-error";
    case "Cancelled":
      return "tag-cancelled";
    default:
      return "tag-queued";
  }
}

function escapeHtml(str: string): string {
  return str
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function renderQueue() {
  if (queue.length === 0) {
    queueBody.innerHTML = `
      <tr>
        <td colspan="9" class="empty-state">
          Paste a link in the top bar or batch box above to start downloading.
        </td>
      </tr>`;
  } else {
    queueBody.innerHTML = "";
    for (const item of queue) {
      const tr = document.createElement("tr");
      tr.className = "row-enter";
      const isRunning =
        item.status === "Downloading" || item.status === "Processing" || item.status === "Converting";
      const errTitle = item.error ? `title="${escapeHtml(item.error)}"` : "";

      tr.innerHTML = `
        <td class="title-cell" title="${escapeHtml(item.title)}">${escapeHtml(item.title)}</td>
        <td>${escapeHtml(item.preset)}</td>
        <td>${escapeHtml(item.quality)}</td>
        <td>${escapeHtml(item.size)}</td>
        <td>
          <div class="progress-wrap">
            <div class="progress-track">
              <div class="progress-fill ${isRunning ? "shimmer" : ""}" style="width:${item.percentNum}%"></div>
            </div>
            <span class="progress-text">${escapeHtml(item.progress)}</span>
          </div>
        </td>
        <td><span class="status-tag ${statusTagClass(item.status)}" ${errTitle}>${escapeHtml(item.status)}</span></td>
        <td>${escapeHtml(item.speed)}</td>
        <td>${escapeHtml(item.eta)}</td>
        <td class="col-act">
          <div class="row-actions">
            ${
              isRunning
                ? `<button class="btn btn-xs btn-danger" data-act="stop" data-id="${item.id}">Stop</button>`
                : `<button class="btn btn-xs btn-ghost" data-act="remove" data-id="${item.id}">✕</button>`
            }
          </div>
        </td>
      `;
      queueBody.appendChild(tr);
    }
  }

  const doneItems = queue.filter((q) => q.status === "Finished");
  if (doneItems.length === 0) {
    completedBody.innerHTML = `<tr><td colspan="5" class="empty-state">No completed downloads yet.</td></tr>`;
  } else {
    completedBody.innerHTML = "";
    for (const item of doneItems) {
      const tr = document.createElement("tr");
      tr.innerHTML = `
        <td class="title-cell" title="${escapeHtml(item.title)}">${escapeHtml(item.title)}</td>
        <td>${escapeHtml(item.preset)}</td>
        <td>${escapeHtml(item.quality)}</td>
        <td>${escapeHtml(item.size)}</td>
        <td><span class="status-tag tag-finished">Finished</span></td>
      `;
      completedBody.appendChild(tr);
    }
  }

  refreshStats();
}

function enqueueItem(link: string, title: string, isSingleTab: boolean) {
  const preset = presetSelect.value || "best";
  const quality = isAudioPreset(preset) ? "N/A" : qualitySelect.value || "Best";
  queue.push({
    id: nextId++,
    link,
    title: title || link,
    path: outputPathInput.value,
    preset,
    quality,
    isSingleTab,
    size: "-",
    progress: "0%",
    percentNum: 0,
    status: "Queued",
    speed: "-",
    eta: "-",
    error: null,
  });
}

async function pumpQueue() {
  const maxConc = Math.max(1, Math.min(6, config.general.max_concurrent || 3));
  while (activeIds.size < maxConc) {
    const nextItem = queue.find((q) => q.status === "Queued");
    if (!nextItem) break;

    nextItem.status = "Downloading";
    activeIds.add(nextItem.id);

    await invoke("start_download", {
      req: {
        id: nextItem.id,
        link: nextItem.link,
        path: nextItem.path,
        preset: nextItem.preset,
        quality: nextItem.quality,
        is_single_tab: nextItem.isSingleTab,
      },
      cfg: config,
    });
  }
  renderQueue();
}

function renderPlaylistTable() {
  const filter = playlistFilterInput.value.trim().toLowerCase();
  const visible = currentPlaylistEntries.filter((e) => e.title.toLowerCase().includes(filter));

  playlistBody.innerHTML = "";
  for (const entry of visible) {
    const tr = document.createElement("tr");
    const checked = selectedPlaylistUrls.has(entry.url) ? "checked" : "";
    tr.innerHTML = `
      <td><input type="checkbox" class="pl-check" data-url="${escapeHtml(entry.url)}" ${checked} /></td>
      <td>${entry.index}</td>
      <td>${escapeHtml(entry.title)}</td>
      <td>${escapeHtml(entry.duration)}</td>
    `;
    playlistBody.appendChild(tr);
  }
  plMasterCheck.checked = visible.length > 0 && visible.every((e) => selectedPlaylistUrls.has(e.url));
}

async function handleFetchPlaylist(urlOverride?: string) {
  const raw = (urlOverride ?? playlistUrlInput.value).trim();
  if (!raw) return;

  playlistUrlInput.value = raw;
  btnFetchPlaylist.disabled = true;
  btnFetchPlaylist.textContent = "Fetching...";
  try {
    const info = await invoke<PlaylistInfo>("fetch_playlist", { url: raw });
    currentPlaylistEntries = info.entries;
    selectedPlaylistUrls.clear();
    for (const e of currentPlaylistEntries) selectedPlaylistUrls.add(e.url);

    playlistTitleEl.textContent = info.title;
    playlistSubtitleEl.textContent = `${info.entries.length} videos ready`;
    playlistFilterInput.value = "";
    renderPlaylistTable();
    playlistResultsCard.classList.remove("hidden");
    switchView("playlists");
  } catch (err) {
    showToast(`Playlist error: ${err}`);
  } finally {
    btnFetchPlaylist.disabled = false;
    btnFetchPlaylist.textContent = "Fetch Playlist";
  }
}

async function handleQuickAdd() {
  const raw = quickUrlInput.value.trim();
  if (!raw) return;
  const cleaned = await invoke<string>("clean_url", { raw });
  if (!cleaned) return;

  const isPl = await invoke<boolean>("check_is_playlist", { raw: cleaned });
  if (isPl && !cleaned.includes("watch?")) {
    quickUrlInput.value = "";
    await handleFetchPlaylist(cleaned);
    return;
  }

  enqueueItem(cleaned, cleaned, true);
  quickUrlInput.value = "";
  renderQueue();
  switchView("downloader");
  showToast("Added to download queue");
}

async function init() {
  appInfo = await invoke<AppInfo>("get_app_info");
  config = await invoke<AppConfig>("get_config");

  versionBadge.textContent = `v${appInfo.version}`;
  modeBadge.textContent = appInfo.portable ? "Portable" : "Installed";
  infoMode.textContent = appInfo.portable ? "Portable (isolated data/)" : "Installed (AppData)";
  infoDataDir.textContent = appInfo.data_dir;
  infoBinDir.textContent = appInfo.bin_dir;

  outputPathInput.value = config.general.path;
  folderLabel.textContent = folderBaseName(config.general.path);

  setConcurrent.value = String(config.general.max_concurrent || 3);
  setGlobalArgs.value = config.general.global_args || "";
  setUpdateYtdlp.checked = config.general.update_ytdlp;
  setNoPlaylist.checked = config.general.no_playlist_single;

  const presetNames = Object.keys(config.presets);
  presetSelect.innerHTML = presetNames
    .map((name) => `<option value="${escapeHtml(name)}">${escapeHtml(name)}</option>`)
    .join("");
  if (presetNames[config.general.current_preset]) {
    presetSelect.selectedIndex = config.general.current_preset;
  }

  qualitySelect.innerHTML = QUALITY_OPTIONS.map((q) => `<option value="${q}">${q}</option>`).join("");
  if (QUALITY_OPTIONS[config.general.current_quality]) {
    qualitySelect.selectedIndex = config.general.current_quality;
  }
  updateQualityState();
  renderQueue();

  await listen<DepStatusPayload>("dep-status", (event) => {
    const p = event.payload;
    if (p.state === "ready") appInfo.dependencies_ready = true;
    setDepStatus(p.state, p.message);
  });

  await listen<DownloadProgressEvent>("download-progress", (event) => {
    const ev = event.payload;
    const item = queue.find((q) => q.id === ev.id);
    if (!item) return;

    item.status = ev.status as QueueItem["status"];
    item.size = ev.size;
    item.progress = ev.progress;
    item.percentNum = parsePercent(ev.progress);
    item.speed = ev.speed;
    item.eta = ev.eta;
    if (ev.title) item.title = ev.title;
    if (ev.error) item.error = ev.error;

    if (item.status === "Finished" || item.status === "ERROR" || item.status === "Cancelled") {
      activeIds.delete(item.id);
      void pumpQueue();
    } else {
      renderQueue();
    }
  });

  if (appInfo.dependencies_ready) setDepStatus("ready", "Ready");

  setTimeout(() => {
    void invoke("setup_dependencies", { updateYtdlp: config.general.update_ytdlp });
  }, 800);

  // Sidebar Navigation
  document.querySelectorAll(".nav-item").forEach((btn) => {
    btn.addEventListener("click", () => {
      const view = (btn as HTMLElement).dataset.view;
      if (view) switchView(view);
    });
  });

  // Topbar Quick URL
  document.getElementById("btn-quick-paste")!.addEventListener("click", async () => {
    try {
      const text = await navigator.clipboard.readText();
      quickUrlInput.value = text;
      quickUrlInput.focus();
    } catch {
      showToast("Clipboard access denied");
    }
  });

  document.getElementById("btn-quick-add")!.addEventListener("click", () => void handleQuickAdd());
  quickUrlInput.addEventListener("keydown", (e) => {
    if (e.key === "Enter") void handleQuickAdd();
  });

  const pickFolder = async () => {
    const selected = await open({
      directory: true,
      multiple: false,
      defaultPath: outputPathInput.value,
    });
    if (typeof selected === "string" && selected) {
      outputPathInput.value = selected;
      folderLabel.textContent = folderBaseName(selected);
      config.general.path = selected;
      await invoke("save_config", { cfg: config });
      showToast(`Save folder: ${folderLabel.textContent}`);
    }
  };

  document.getElementById("btn-browse-pill")!.addEventListener("click", () => void pickFolder());
  document.getElementById("btn-browse")!.addEventListener("click", () => void pickFolder());

  const openSaveFolder = () => void invoke("open_folder", { path: outputPathInput.value });
  document.getElementById("btn-open-folder")!.addEventListener("click", openSaveFolder);
  document.getElementById("btn-open-folder-done")!.addEventListener("click", openSaveFolder);

  presetSelect.addEventListener("change", () => {
    updateQualityState();
    config.general.current_preset = presetSelect.selectedIndex;
    void invoke("save_config", { cfg: config });
  });

  qualitySelect.addEventListener("change", () => {
    config.general.current_quality = qualitySelect.selectedIndex;
    void invoke("save_config", { cfg: config });
  });

  document.getElementById("btn-add-queue")!.addEventListener("click", async () => {
    const lines = singleUrlsInput.value
      .split(/\r?\n/)
      .map((l) => l.trim())
      .filter(Boolean);
    if (lines.length === 0) return;

    for (const raw of lines) {
      const cleaned = await invoke<string>("clean_url", { raw });
      if (cleaned) enqueueItem(cleaned, cleaned, true);
    }
    singleUrlsInput.value = "";
    renderQueue();
    showToast(`Added ${lines.length} item(s) to queue`);
  });

  btnStartAll.addEventListener("click", () => void pumpQueue());

  btnStopAll.addEventListener("click", async () => {
    for (const item of queue) {
      if (item.status === "Queued") item.status = "Cancelled";
    }
    await invoke("stop_all_downloads");
    renderQueue();
  });

  document.getElementById("btn-clear-done")!.addEventListener("click", () => {
    for (let i = queue.length - 1; i >= 0; i--) {
      const s = queue[i].status;
      if (s === "Finished" || s === "Cancelled" || s === "ERROR") queue.splice(i, 1);
    }
    renderQueue();
  });

  queueBody.addEventListener("click", (e) => {
    const target = (e.target as HTMLElement).closest("button");
    if (!target) return;
    const id = Number(target.dataset.id);
    if (target.dataset.act === "stop") {
      void invoke("stop_download", { id });
    } else if (target.dataset.act === "remove") {
      const idx = queue.findIndex((q) => q.id === id);
      if (idx !== -1) queue.splice(idx, 1);
      renderQueue();
    }
  });

  // Playlists View
  btnFetchPlaylist.addEventListener("click", () => void handleFetchPlaylist());
  playlistUrlInput.addEventListener("keydown", (e) => {
    if (e.key === "Enter") void handleFetchPlaylist();
  });
  playlistFilterInput.addEventListener("input", renderPlaylistTable);

  playlistBody.addEventListener("change", (e) => {
    const cb = e.target as HTMLInputElement;
    if (!cb.classList.contains("pl-check")) return;
    const url = cb.dataset.url!;
    if (cb.checked) selectedPlaylistUrls.add(url);
    else selectedPlaylistUrls.delete(url);
  });

  plMasterCheck.addEventListener("change", () => {
    const filter = playlistFilterInput.value.trim().toLowerCase();
    for (const entry of currentPlaylistEntries) {
      if (entry.title.toLowerCase().includes(filter)) {
        if (plMasterCheck.checked) selectedPlaylistUrls.add(entry.url);
        else selectedPlaylistUrls.delete(entry.url);
      }
    }
    renderPlaylistTable();
  });

  document.getElementById("btn-pl-select-all")!.addEventListener("click", () => {
    for (const e of currentPlaylistEntries) selectedPlaylistUrls.add(e.url);
    renderPlaylistTable();
  });

  document.getElementById("btn-pl-deselect-all")!.addEventListener("click", () => {
    selectedPlaylistUrls.clear();
    renderPlaylistTable();
  });

  document.getElementById("btn-pl-add")!.addEventListener("click", () => {
    let added = 0;
    for (const entry of currentPlaylistEntries) {
      if (selectedPlaylistUrls.has(entry.url)) {
        enqueueItem(entry.url, entry.title, false);
        added++;
      }
    }
    renderQueue();
    switchView("downloader");
    showToast(`Added ${added} playlist video(s) to queue`);
  });

  // Settings Save
  document.getElementById("btn-settings-save")!.addEventListener("click", async () => {
    config.general.max_concurrent = Math.max(1, Math.min(6, Number(setConcurrent.value) || 3));
    config.general.global_args = setGlobalArgs.value.trim();
    config.general.update_ytdlp = setUpdateYtdlp.checked;
    config.general.no_playlist_single = setNoPlaylist.checked;
    await invoke("save_config", { cfg: config });
    showToast("Settings saved");
  });
}

void init();
