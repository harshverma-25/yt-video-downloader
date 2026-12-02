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
let activeTab: "single" | "playlist" = "single";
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

const tabSingle = document.getElementById("tab-single")!;
const tabPlaylist = document.getElementById("tab-playlist")!;
const panelSingle = document.getElementById("panel-single")!;
const panelPlaylist = document.getElementById("panel-playlist")!;

const singleUrlsInput = document.getElementById("single-urls") as HTMLTextAreaElement;
const playlistUrlInput = document.getElementById("playlist-url") as HTMLInputElement;
const btnFetchPlaylist = document.getElementById("btn-fetch-playlist") as HTMLButtonElement;

const outputPathInput = document.getElementById("output-path") as HTMLInputElement;
const presetSelect = document.getElementById("preset-select") as HTMLSelectElement;
const qualitySelect = document.getElementById("quality-select") as HTMLSelectElement;
const btnAddQueue = document.getElementById("btn-add-queue") as HTMLButtonElement;
const btnStartAll = document.getElementById("btn-start-all") as HTMLButtonElement;
const btnStopAll = document.getElementById("btn-stop-all") as HTMLButtonElement;
const btnClearDone = document.getElementById("btn-clear-done") as HTMLButtonElement;
const queueCountEl = document.getElementById("queue-count")!;
const queueBody = document.getElementById("queue-body")!;

// Playlist Modal
const playlistModal = document.getElementById("playlist-modal")!;
const playlistModalTitle = document.getElementById("playlist-modal-title")!;
const playlistModalSubtitle = document.getElementById("playlist-modal-subtitle")!;
const playlistFilterInput = document.getElementById("playlist-filter") as HTMLInputElement;
const playlistBody = document.getElementById("playlist-body")!;
const plMasterCheck = document.getElementById("pl-master-check") as HTMLInputElement;
const playlistSelectedCount = document.getElementById("playlist-selected-count")!;

// Settings Modal
const settingsModal = document.getElementById("settings-modal")!;
const setConcurrent = document.getElementById("set-concurrent") as HTMLInputElement;
const setGlobalArgs = document.getElementById("set-global-args") as HTMLInputElement;
const setUpdateYtdlp = document.getElementById("set-update-ytdlp") as HTMLInputElement;
const setNoPlaylist = document.getElementById("set-no-playlist") as HTMLInputElement;
const infoDataDir = document.getElementById("info-data-dir")!;
const infoBinDir = document.getElementById("info-bin-dir")!;

function isAudioPreset(presetName: string): boolean {
  const args = config?.presets?.[presetName] || "";
  return args.includes("--extract-audio") || args.includes("-x");
}

function updateQualityState() {
  const audio = isAudioPreset(presetSelect.value);
  qualitySelect.disabled = audio;
}

function setDepStatus(state: DepStatusPayload["state"], message: string) {
  depStatusEl.className = `status-pill status-${state}`;
  depStatusText.textContent = message;
  depsReady = state === "ready" || appInfo?.dependencies_ready;
  refreshControls();
}

function refreshControls() {
  const hasQueued = queue.some((q) => q.status === "Queued");
  const hasActive = activeIds.size > 0;
  btnStartAll.disabled = !depsReady || !hasQueued;
  btnStopAll.disabled = !hasActive;
  queueCountEl.textContent = `${queue.length} item${queue.length === 1 ? "" : "s"}`;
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

function renderQueue() {
  if (queue.length === 0) {
    queueBody.innerHTML = `
      <tr id="empty-row">
        <td colspan="9" class="empty-state">
          Paste a video or playlist URL above and click <strong>Add to Queue</strong> to begin.
        </td>
      </tr>`;
    refreshControls();
    return;
  }

  queueBody.innerHTML = "";
  for (const item of queue) {
    const tr = document.createElement("tr");
    tr.dataset.id = String(item.id);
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
            <div class="progress-fill" style="width:${item.percentNum}%"></div>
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
              ? `<button class="btn btn-xs btn-danger-ghost" data-act="stop" data-id="${item.id}">Stop</button>`
              : `<button class="btn btn-xs btn-ghost" data-act="remove" data-id="${item.id}">✕</button>`
          }
        </div>
      </td>
    `;
    queueBody.appendChild(tr);
  }
  refreshControls();
}

function escapeHtml(str: string): string {
  return str
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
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

function renderPlaylistModal() {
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
  playlistSelectedCount.textContent = `${selectedPlaylistUrls.size} selected`;
  plMasterCheck.checked = visible.length > 0 && visible.every((e) => selectedPlaylistUrls.has(e.url));
}

async function handleFetchPlaylist() {
  const raw = playlistUrlInput.value.trim();
  if (!raw) return;

  btnFetchPlaylist.disabled = true;
  btnFetchPlaylist.textContent = "Fetching...";
  try {
    const info = await invoke<PlaylistInfo>("fetch_playlist", { url: raw });
    currentPlaylistEntries = info.entries;
    selectedPlaylistUrls.clear();
    for (const e of currentPlaylistEntries) selectedPlaylistUrls.add(e.url);

    playlistModalTitle.textContent = info.title;
    playlistModalSubtitle.textContent = `${info.entries.length} videos found`;
    playlistFilterInput.value = "";
    renderPlaylistModal();
    playlistModal.classList.remove("hidden");
  } catch (err) {
    alert(`Playlist error: ${err}`);
  } finally {
    btnFetchPlaylist.disabled = false;
    btnFetchPlaylist.textContent = "Fetch Playlist Videos";
  }
}

async function init() {
  appInfo = await invoke<AppInfo>("get_app_info");
  config = await invoke<AppConfig>("get_config");

  versionBadge.textContent = `v${appInfo.version}`;
  modeBadge.textContent = appInfo.portable ? "Portable" : "Installed";
  infoDataDir.textContent = appInfo.data_dir;
  infoBinDir.textContent = appInfo.bin_dir;

  outputPathInput.value = config.general.path;

  const presetNames = Object.keys(config.presets);
  presetSelect.innerHTML = presetNames
    .map((name) => `<option value="${escapeHtml(name)}">${escapeHtml(name)}</option>`)
    .join("");
  if (presetNames[config.general.current_preset]) {
    presetSelect.selectedIndex = config.general.current_preset;
  }

  qualitySelect.innerHTML = QUALITY_OPTIONS.map(
    (q) => `<option value="${q}">${q}</option>`
  ).join("");
  if (QUALITY_OPTIONS[config.general.current_quality]) {
    qualitySelect.selectedIndex = config.general.current_quality;
  }
  updateQualityState();

  await listen<DepStatusPayload>("dep-status", (event) => {
    const p = event.payload;
    if (p.state === "ready") {
      appInfo.dependencies_ready = true;
    }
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

  if (appInfo.dependencies_ready) {
    setDepStatus("ready", "Ready");
  }

  // Defer background dependency/update check slightly so UI paints immediately
  setTimeout(() => {
    void invoke("setup_dependencies", { updateYtdlp: config.general.update_ytdlp });
  }, 900);

  // Wire UI Events
  tabSingle.addEventListener("click", () => {
    activeTab = "single";
    tabSingle.classList.add("active");
    tabPlaylist.classList.remove("active");
    panelSingle.classList.add("active");
    panelPlaylist.classList.remove("active");
  });

  tabPlaylist.addEventListener("click", () => {
    activeTab = "playlist";
    tabPlaylist.classList.add("active");
    tabSingle.classList.remove("active");
    panelPlaylist.classList.add("active");
    panelSingle.classList.remove("active");
  });

  document.getElementById("btn-paste")!.addEventListener("click", async () => {
    try {
      const text = await navigator.clipboard.readText();
      if (activeTab === "single") {
        singleUrlsInput.value = singleUrlsInput.value
          ? `${singleUrlsInput.value.trim()}\n${text}`
          : text;
      } else {
        playlistUrlInput.value = text;
      }
    } catch {
      // Clipboard permission fallback
    }
  });

  document.getElementById("btn-clear-input")!.addEventListener("click", () => {
    if (activeTab === "single") singleUrlsInput.value = "";
    else playlistUrlInput.value = "";
  });

  presetSelect.addEventListener("change", () => {
    updateQualityState();
    config.general.current_preset = presetSelect.selectedIndex;
    void invoke("save_config", { cfg: config });
  });

  qualitySelect.addEventListener("change", () => {
    config.general.current_quality = qualitySelect.selectedIndex;
    void invoke("save_config", { cfg: config });
  });

  document.getElementById("btn-browse")!.addEventListener("click", async () => {
    const selected = await open({
      directory: true,
      multiple: false,
      defaultPath: outputPathInput.value,
    });
    if (typeof selected === "string" && selected) {
      outputPathInput.value = selected;
      config.general.path = selected;
      void invoke("save_config", { cfg: config });
    }
  });

  document.getElementById("btn-open-folder")!.addEventListener("click", () => {
    void invoke("open_folder", { path: outputPathInput.value });
  });

  btnAddQueue.addEventListener("click", async () => {
    if (activeTab === "playlist") {
      await handleFetchPlaylist();
      return;
    }
    const lines = singleUrlsInput.value
      .split(/\r?\n/)
      .map((l) => l.trim())
      .filter(Boolean);
    for (const raw of lines) {
      const cleaned = await invoke<string>("clean_url", { raw });
      if (cleaned) enqueueItem(cleaned, cleaned, true);
    }
    singleUrlsInput.value = "";
    renderQueue();
  });

  btnStartAll.addEventListener("click", () => {
    void pumpQueue();
  });

  btnStopAll.addEventListener("click", async () => {
    for (const item of queue) {
      if (item.status === "Queued") item.status = "Cancelled";
    }
    await invoke("stop_all_downloads");
    renderQueue();
  });

  btnClearDone.addEventListener("click", () => {
    for (let i = queue.length - 1; i >= 0; i--) {
      const s = queue[i].status;
      if (s === "Finished" || s === "Cancelled" || s === "ERROR") {
        queue.splice(i, 1);
      }
    }
    renderQueue();
  });

  queueBody.addEventListener("click", (e) => {
    const target = (e.target as HTMLElement).closest("button");
    if (!target) return;
    const id = Number(target.dataset.id);
    const act = target.dataset.act;
    if (act === "stop") {
      void invoke("stop_download", { id });
    } else if (act === "remove") {
      const idx = queue.findIndex((q) => q.id === id);
      if (idx !== -1) queue.splice(idx, 1);
      renderQueue();
    }
  });

  // Playlist Modal Events
  btnFetchPlaylist.addEventListener("click", () => void handleFetchPlaylist());
  playlistUrlInput.addEventListener("keydown", (e) => {
    if (e.key === "Enter") void handleFetchPlaylist();
  });

  playlistFilterInput.addEventListener("input", renderPlaylistModal);

  playlistBody.addEventListener("change", (e) => {
    const cb = e.target as HTMLInputElement;
    if (!cb.classList.contains("pl-check")) return;
    const url = cb.dataset.url!;
    if (cb.checked) selectedPlaylistUrls.add(url);
    else selectedPlaylistUrls.delete(url);
    playlistSelectedCount.textContent = `${selectedPlaylistUrls.size} selected`;
  });

  plMasterCheck.addEventListener("change", () => {
    const filter = playlistFilterInput.value.trim().toLowerCase();
    for (const entry of currentPlaylistEntries) {
      if (entry.title.toLowerCase().includes(filter)) {
        if (plMasterCheck.checked) selectedPlaylistUrls.add(entry.url);
        else selectedPlaylistUrls.delete(entry.url);
      }
    }
    renderPlaylistModal();
  });

  document.getElementById("btn-pl-select-all")!.addEventListener("click", () => {
    for (const e of currentPlaylistEntries) selectedPlaylistUrls.add(e.url);
    renderPlaylistModal();
  });

  document.getElementById("btn-pl-deselect-all")!.addEventListener("click", () => {
    selectedPlaylistUrls.clear();
    renderPlaylistModal();
  });

  const closePlaylistModal = () => playlistModal.classList.add("hidden");
  document.getElementById("btn-close-playlist")!.addEventListener("click", closePlaylistModal);
  document.getElementById("btn-pl-cancel")!.addEventListener("click", closePlaylistModal);

  document.getElementById("btn-pl-add")!.addEventListener("click", () => {
    for (const entry of currentPlaylistEntries) {
      if (selectedPlaylistUrls.has(entry.url)) {
        enqueueItem(entry.url, entry.title, false);
      }
    }
    closePlaylistModal();
    renderQueue();
  });

  // Settings Modal Events
  document.getElementById("btn-settings")!.addEventListener("click", () => {
    setConcurrent.value = String(config.general.max_concurrent || 3);
    setGlobalArgs.value = config.general.global_args || "";
    setUpdateYtdlp.checked = config.general.update_ytdlp;
    setNoPlaylist.checked = config.general.no_playlist_single;
    settingsModal.classList.remove("hidden");
  });

  const closeSettings = () => settingsModal.classList.add("hidden");
  document.getElementById("btn-close-settings")!.addEventListener("click", closeSettings);
  document.getElementById("btn-settings-cancel")!.addEventListener("click", closeSettings);

  document.getElementById("btn-settings-save")!.addEventListener("click", async () => {
    config.general.max_concurrent = Math.max(1, Math.min(6, Number(setConcurrent.value) || 3));
    config.general.global_args = setGlobalArgs.value.trim();
    config.general.update_ytdlp = setUpdateYtdlp.checked;
    config.general.no_playlist_single = setNoPlaylist.checked;
    await invoke("save_config", { cfg: config });
    closeSettings();
  });
}

void init();

