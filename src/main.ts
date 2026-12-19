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

interface UpdateInfo {
  has_update: boolean;
  current_version: string;
  latest_version: string;
  download_url: string;
}

interface GeneralConfig {
  current_preset: number;
  current_quality: number;
  path: string;
  global_args: string;
  update_ytdlp: boolean;
  max_concurrent: number;
  no_playlist_single: boolean;
  embed_thumbnail: boolean;
  embed_subs: boolean;
  embed_chapters: boolean;
  sponsorblock: boolean;
  use_aria2c: boolean;
  force_ipv4: boolean;
}

interface AppConfig {
  general: GeneralConfig;
  presets: Record<string, string>;
}

interface DepStatusPayload {
  state: "checking" | "downloading" | "updating" | "ready" | "warning";
  message: string;
  missing: string[];
  progress?: number | null;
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

interface VideoMeta {
  title: string;
  author: string;
  thumbnail_url: string;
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
  author: string;
  thumbnail: string;
  path: string;
  preset: string;
  quality: string;
  isSingleTab: boolean;
  size: string;
  progress: string;
  percentNum: number;
  status:
    | "Queued"
    | "Resolving"
    | "Downloading"
    | "Processing"
    | "Converting"
    | "Paused"
    | "Finished"
    | "ERROR"
    | "Cancelled";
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
let selectedPreset = "best";
let selectedQuality = "Best";
let queueFilter: "all" | "active" | "done" = "all";
let batchOpen = false;
let currentPlaylistEntries: PlaylistEntry[] = [];
const selectedPlaylistUrls = new Set<string>();

// DOM
const versionBadge = document.getElementById("version-badge")!;
const modeBadge = document.getElementById("mode-badge")!;
const depStatusEl = document.getElementById("dep-status")!;
const depStatusText = document.getElementById("dep-status-text")!;
const depProgressTrack = document.getElementById("dep-progress-track")!;
const depProgressFill = document.getElementById("dep-progress-fill")!;
const engineToolsTag = document.getElementById("engine-tools-tag")!;
const btnAppUpdate = document.getElementById("btn-app-update") as HTMLButtonElement;
const updatePillText = document.getElementById("update-pill-text")!;
const folderLabel = document.getElementById("folder-label")!;
const navActivePill = document.getElementById("nav-active-pill")!;

const quickUrlInput = document.getElementById("quick-url") as HTMLInputElement;
const batchDrawer = document.getElementById("batch-drawer")!;
const batchUrlsInput = document.getElementById("batch-urls") as HTMLTextAreaElement;
const btnBatchToggle = document.getElementById("btn-batch-toggle")!;
const btnDownloadNow = document.getElementById("btn-download-now") as HTMLButtonElement;

const presetSegmented = document.getElementById("preset-segmented")!;
const qualityDropdown = document.getElementById("quality-dropdown")!;
const qualityTrigger = document.getElementById("quality-trigger") as HTMLButtonElement;
const qualityLabel = document.getElementById("quality-label")!;
const qualityMenu = document.getElementById("quality-menu")!;

const urlPreview = document.getElementById("url-preview")!;
const previewThumb = document.getElementById("preview-thumb") as HTMLImageElement;
const previewTitle = document.getElementById("preview-title")!;
const previewAuthor = document.getElementById("preview-author")!;
const btnPreviewPlaylist = document.getElementById("btn-preview-playlist") as HTMLButtonElement;
const btnPreviewDismiss = document.getElementById("btn-preview-dismiss") as HTMLButtonElement;
const queueCountEl = document.getElementById("queue-count")!;
const liveSummaryEl = document.getElementById("live-summary")!;
const liveSummaryText = document.getElementById("live-summary-text")!;
const statActiveEl = document.getElementById("stat-active")!;
const statSpeedEl = document.getElementById("stat-speed")!;
const statQueuedEl = document.getElementById("stat-queued")!;
const statDoneEl = document.getElementById("stat-done")!;
const btnStartQueued = document.getElementById("btn-start-queued") as HTMLButtonElement;
const btnRetryFailed = document.getElementById("btn-retry-failed") as HTMLButtonElement;
const btnStopAll = document.getElementById("btn-stop-all") as HTMLButtonElement;
const queueListEl = document.getElementById("queue-list")!;

const playlistUrlInput = document.getElementById("playlist-url") as HTMLInputElement;
const btnFetchPlaylist = document.getElementById("btn-fetch-playlist") as HTMLButtonElement;
const playlistEmpty = document.getElementById("playlist-empty")!;
const playlistResultsCard = document.getElementById("playlist-results-card")!;
const playlistTitleEl = document.getElementById("playlist-title")!;
const playlistSubtitleEl = document.getElementById("playlist-subtitle")!;
const playlistFilterInput = document.getElementById("playlist-filter") as HTMLInputElement;
const playlistBody = document.getElementById("playlist-body")!;
const plMasterCheck = document.getElementById("pl-master-check") as HTMLInputElement;
const btnPlDownload = document.getElementById("btn-pl-download") as HTMLButtonElement;

const outputPathInput = document.getElementById("output-path") as HTMLInputElement;
const setConcurrent = document.getElementById("set-concurrent") as HTMLInputElement;
const setGlobalArgs = document.getElementById("set-global-args") as HTMLInputElement;
const setUpdateYtdlp = document.getElementById("set-update-ytdlp") as HTMLInputElement;
const setNoPlaylist = document.getElementById("set-no-playlist") as HTMLInputElement;
const setEmbedThumb = document.getElementById("set-embed-thumb") as HTMLInputElement;
const setEmbedSubs = document.getElementById("set-embed-subs") as HTMLInputElement;
const setEmbedChapters = document.getElementById("set-embed-chapters") as HTMLInputElement;
const setSponsorblock = document.getElementById("set-sponsorblock") as HTMLInputElement;
const setAria2c = document.getElementById("set-aria2c") as HTMLInputElement;
const setForceIpv4 = document.getElementById("set-force-ipv4") as HTMLInputElement;
const infoMode = document.getElementById("info-mode")!;
const infoDataDir = document.getElementById("info-data-dir")!;
const infoBinDir = document.getElementById("info-bin-dir")!;
const toastEl = document.getElementById("toast")!;

let toastTimer: number | undefined;
function showToast(msg: string) {
  toastEl.textContent = msg;
  toastEl.classList.remove("hidden");
  clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => toastEl.classList.add("hidden"), 2400);
}

function switchView(viewName: string) {
  document.querySelectorAll(".nav-btn").forEach((btn) => {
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
  const isAudio = isAudioPreset(selectedPreset);
  qualityTrigger.disabled = isAudio;
  qualityLabel.textContent = isAudio ? "Audio" : selectedQuality;
  if (isAudio) closeQualityMenu();
}

function closeQualityMenu() {
  qualityMenu.classList.add("hidden");
  qualityTrigger.setAttribute("aria-expanded", "false");
}

function updatePlaylistDownloadBtn() {
  const count = selectedPlaylistUrls.size;
  btnPlDownload.textContent = count > 0 ? `Download Selected (${count})` : "Download Selected";
  btnPlDownload.disabled = !depsReady || count === 0;
}

const QUEUE_STORAGE_KEY = "ytvd_queue_v1";
let saveQueueTimer: number | undefined;
function scheduleSaveQueue() {
  clearTimeout(saveQueueTimer);
  saveQueueTimer = window.setTimeout(() => {
    try {
      const snapshot = queue.slice(-100);
      localStorage.setItem(QUEUE_STORAGE_KEY, JSON.stringify({ nextId, items: snapshot }));
    } catch {
      // ignore quota/storage errors
    }
  }, 250);
}

function loadQueueState() {
  try {
    const raw = localStorage.getItem(QUEUE_STORAGE_KEY);
    if (!raw) return;
    const parsed = JSON.parse(raw) as { nextId?: number; items?: QueueItem[] };
    if (Array.isArray(parsed.items)) {
      for (const item of parsed.items) {
        if (!item || typeof item.id !== "number" || typeof item.link !== "string") continue;
        if (isItemRunning(item.status)) {
          item.status = "Paused";
          item.speed = "-";
          item.eta = "-";
        }
        queue.push(item);
      }
    }
    if (typeof parsed.nextId === "number" && parsed.nextId > nextId) {
      nextId = parsed.nextId;
    } else {
      const maxId = queue.reduce((m, it) => Math.max(m, it.id), 0);
      nextId = Math.max(nextId, maxId + 1);
    }
  } catch {
    // ignore corrupt storage
  }
}

function setDepStatus(state: DepStatusPayload["state"], message: string, progress?: number | null) {
  depStatusEl.className = `engine-status status-${state}`;
  depStatusText.textContent = message;
  if (state === "downloading" && typeof progress === "number") {
    depProgressTrack.classList.remove("hidden");
    depProgressFill.style.width = `${Math.max(2, Math.min(100, progress))}%`;
  } else {
    depProgressTrack.classList.add("hidden");
    depProgressFill.style.width = "0%";
  }
  if (state === "ready") {
    depsReady = true;
    appInfo.dependencies_ready = true;
    engineToolsTag.textContent = "FFmpeg OK";
    engineToolsTag.classList.remove("warn");
  } else if (state === "warning") {
    depsReady = false;
    engineToolsTag.textContent = "Missing";
    engineToolsTag.classList.add("warn");
  } else {
    depsReady = appInfo?.dependencies_ready ?? false;
    engineToolsTag.textContent = "Syncing";
    engineToolsTag.classList.remove("warn");
  }
  btnDownloadNow.disabled = !depsReady;
  updatePlaylistDownloadBtn();
  refreshSummary();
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
  if (kib <= 0) return "0 KB/s";
  if (kib >= 1024) return `${(kib / 1024).toFixed(1)} MB/s`;
  return `${Math.round(kib)} KB/s`;
}

function refreshSummary() {
  const queuedCount = queue.filter((q) => q.status === "Queued").length;
  const activeCount = activeIds.size;

  let totalKiB = 0;
  for (const item of queue) {
    if (item.status === "Downloading") totalKiB += parseSpeedKiB(item.speed);
  }

  if (activeCount > 0) {
    const parts = [`${activeCount} active`, formatTotalSpeed(totalKiB)];
    if (queuedCount > 0) parts.push(`${queuedCount} queued`);
    liveSummaryText.textContent = parts.join(" · ");
    liveSummaryEl.classList.add("active");
  } else if (queuedCount > 0) {
    liveSummaryText.textContent = `${queuedCount} queued`;
    liveSummaryEl.classList.remove("active");
  } else {
    liveSummaryText.textContent = "Idle";
    liveSummaryEl.classList.remove("active");
  }

  const failedCount = queue.filter((q) => q.status === "ERROR" || q.status === "Cancelled").length;
  const doneCount = queue.filter((q) => q.status === "Finished").length;
  statActiveEl.textContent = String(activeCount);
  statSpeedEl.textContent = formatTotalSpeed(totalKiB);
  statQueuedEl.textContent = String(queuedCount);
  statDoneEl.textContent = String(doneCount);
  navActivePill.textContent = String(activeCount);
  navActivePill.classList.toggle("running", activeCount > 0);
  btnStartQueued.classList.toggle("hidden", queuedCount === 0 || !depsReady);
  btnRetryFailed.classList.toggle("hidden", failedCount === 0 || !depsReady);
  btnStopAll.disabled = activeCount === 0;
  queueCountEl.textContent = String(queue.length);
}

function parsePercent(p: string): number {
  const num = parseFloat(p.replace("%", "").trim());
  return Number.isFinite(num) ? Math.max(0, Math.min(100, num)) : 0;
}

function statusClass(status: QueueItem["status"]): string {
  switch (status) {
    case "Resolving":
      return "st-resolving";
    case "Downloading":
      return "st-downloading";
    case "Processing":
      return "st-processing";
    case "Converting":
      return "st-converting";
    case "Finished":
      return "st-finished";
    case "ERROR":
      return "st-error";
    case "Paused":
      return "st-paused";
    case "Cancelled":
      return "st-cancelled";
    default:
      return "st-queued";
  }
}

function escapeHtml(str: string): string {
  return str
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function isItemRunning(status: QueueItem["status"]): boolean {
  return (
    status === "Resolving" ||
    status === "Downloading" ||
    status === "Processing" ||
    status === "Converting"
  );
}

function buildActionButtonsHtml(item: QueueItem): string {
  const isRunning = isItemRunning(item.status);
  const isDone = item.status === "Finished";
  const isPaused = item.status === "Paused";
  const canRetry = item.status === "ERROR" || item.status === "Cancelled";

  let actionBtn = "";
  if (isRunning) {
    actionBtn = `
      <button class="btn btn-secondary btn-xs" data-act="pause" data-id="${item.id}">Pause</button>
      <button class="btn btn-danger btn-xs" data-act="stop" data-id="${item.id}">Stop</button>
    `;
  } else if (isPaused) {
    actionBtn = `<button class="btn btn-secondary btn-xs" data-act="resume" data-id="${item.id}">Resume</button>`;
  } else if (isDone) {
    actionBtn = `<button class="btn btn-secondary btn-xs" data-act="folder" data-id="${item.id}">Open</button>`;
  } else if (canRetry) {
    actionBtn = `<button class="btn btn-secondary btn-xs" data-act="retry" data-id="${item.id}">Retry</button>`;
  }

  return `${actionBtn}<button class="btn btn-ghost btn-xs" data-act="copy" data-id="${item.id}" title="Copy URL">Copy</button>${!isRunning ? `<button class="btn btn-ghost btn-xs" data-act="remove" data-id="${item.id}" title="Remove">✕</button>` : ""}`;
}

function buildRowSubHtml(item: QueueItem): string {
  const isRunning = isItemRunning(item.status);
  const isErr = item.status === "ERROR";
  if (isErr && item.error) {
    return `<div class="row-error" title="${escapeHtml(item.error)}">${escapeHtml(item.error)}</div>`;
  }
  const metaParts = [item.preset.toUpperCase(), item.quality];
  if (item.author) metaParts.unshift(item.author);
  if (item.size !== "-") metaParts.push(item.size);
  if (isRunning && item.eta !== "-") metaParts.push(`ETA ${item.eta}`);
  return `<div class="row-sub">
    <span class="status-label ${statusClass(item.status)}">${escapeHtml(item.status)}</span>
    <span>·</span>
    <span>${metaParts.map(escapeHtml).join(" · ")}</span>
  </div>`;
}

function updateQueueRow(item: QueueItem) {
  const row = queueListEl.querySelector(`.queue-row[data-row-id="${item.id}"]`) as HTMLElement | null;
  if (!row) {
    renderQueue();
    return;
  }

  const isRunning = isItemRunning(item.status);
  const isDone = item.status === "Finished";
  const isErr = item.status === "ERROR";
  const isIndeterminate = item.status === "Resolving" || (item.status === "Downloading" && item.percentNum === 0);

  // Update thumbnail only when transitioning from placeholder to real image
  const thumbBox = row.querySelector(".thumb-box");
  if (thumbBox && item.thumbnail && !thumbBox.querySelector("img")) {
    thumbBox.innerHTML = `<img src="${escapeHtml(item.thumbnail)}" alt="" loading="lazy" />`;
  }

  const titleEl = row.querySelector(".row-title") as HTMLElement | null;
  if (titleEl && titleEl.textContent !== item.title) {
    titleEl.textContent = item.title;
    titleEl.title = item.title;
  }

  const infoEl = row.querySelector(".row-info");
  if (infoEl) {
    const subContainer = infoEl.querySelector(".row-sub, .row-error");
    const nextSubHtml = buildRowSubHtml(item);
    if (subContainer && subContainer.outerHTML !== nextSubHtml) {
      subContainer.outerHTML = nextSubHtml;
    }
  }

  const progSpans = row.querySelectorAll(".prog-meta span");
  if (progSpans.length >= 2) {
    progSpans[0].textContent = isRunning ? item.speed : isDone ? "Saved" : "";
    progSpans[1].textContent = item.progress;
  }

  const fillEl = row.querySelector(".prog-fill") as HTMLElement | null;
  if (fillEl) {
    fillEl.style.width = isIndeterminate ? "38%" : `${item.percentNum}%`;
    fillEl.className = `prog-fill ${isDone ? "done" : isErr ? "err" : isIndeterminate ? "indeterminate" : isRunning ? "active" : ""}`;
  }

  // Only replace action buttons if status group changed, preserving click targets
  const btnMode = isRunning ? "running" : item.status;
  if (row.dataset.btnMode !== btnMode) {
    row.dataset.btnMode = btnMode;
    const btnsEl = row.querySelector(".row-btns");
    if (btnsEl) {
      btnsEl.innerHTML = buildActionButtonsHtml(item);
    }
  }

  refreshSummary();
  scheduleSaveQueue();
}

function renderQueue() {
  const filtered = queue.filter((item) => {
    if (queueFilter === "active") {
      return (
        item.status === "Queued" ||
        isItemRunning(item.status) ||
        item.status === "Paused"
      );
    }
    if (queueFilter === "done") {
      return item.status === "Finished" || item.status === "ERROR" || item.status === "Cancelled";
    }
    return true;
  });

  if (filtered.length === 0) {
    queueListEl.innerHTML = `
      <div class="queue-empty">
        <div class="empty-orb">
          <div class="empty-ring"></div>
          <div class="empty-icon-box">
            <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9">
              <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" />
              <polyline points="7 10 12 15 17 10" />
              <line x1="12" y1="15" x2="12" y2="3" />
            </svg>
          </div>
        </div>
        <div class="empty-title">${queue.length === 0 ? "No downloads yet" : "Nothing in this filter"}</div>
        <div class="empty-sub">Paste a video or playlist link above, or drop a link anywhere.</div>
        ${queue.length === 0 ? `<button class="btn btn-secondary btn-xs" data-act="empty-paste" style="margin-top:4px">Paste from Clipboard</button>` : ""}
      </div>`;
    refreshSummary();
    return;
  }

  queueListEl.innerHTML = "";
  for (const item of filtered) {
    const isRunning = isItemRunning(item.status);
    const isDone = item.status === "Finished";
    const isErr = item.status === "ERROR";
    const isIndeterminate = item.status === "Resolving" || (item.status === "Downloading" && item.percentNum === 0);

    const row = document.createElement("div");
    row.className = "queue-row";
    row.dataset.rowId = String(item.id);
    row.dataset.btnMode = isRunning ? "running" : item.status;

    const thumbHtml = item.thumbnail
      ? `<img src="${escapeHtml(item.thumbnail)}" alt="" loading="lazy" />`
      : `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6"><polygon points="6 4 20 12 6 20 6 4" /></svg>`;

    row.innerHTML = `
      <div class="thumb-box">${thumbHtml}</div>

      <div class="row-info">
        <div class="row-title" title="${escapeHtml(item.title)}">${escapeHtml(item.title)}</div>
        ${buildRowSubHtml(item)}
      </div>

      <div class="row-prog">
        <div class="prog-meta">
          <span>${isRunning ? escapeHtml(item.speed) : isDone ? "Saved" : ""}</span>
          <span>${escapeHtml(item.progress)}</span>
        </div>
        <div class="prog-track">
          <div class="prog-fill ${isDone ? "done" : isErr ? "err" : isIndeterminate ? "indeterminate" : isRunning ? "active" : ""}" style="width:${isIndeterminate ? "38%" : `${item.percentNum}%`}"></div>
        </div>
      </div>

      <div class="row-btns">
        ${buildActionButtonsHtml(item)}
      </div>
    `;
    queueListEl.appendChild(row);
  }

  refreshSummary();
  scheduleSaveQueue();
}

function enqueueItem(link: string, title: string, isSingleTab: boolean) {
  const quality = isAudioPreset(selectedPreset) ? "Audio" : selectedQuality || "Best";
  const item: QueueItem = {
    id: nextId++,
    link,
    title: title || link,
    author: "",
    thumbnail: "",
    path: outputPathInput.value,
    preset: selectedPreset,
    quality,
    isSingleTab,
    size: "-",
    progress: "0%",
    percentNum: 0,
    status: "Queued",
    speed: "-",
    eta: "-",
    error: null,
  };
  queue.push(item);

  // Fetch lightweight oEmbed title + thumbnail asynchronously
  void invoke<VideoMeta | null>("fetch_video_meta", { url: link }).then((meta) => {
    if (!meta) return;
    if (meta.title && item.title === item.link) item.title = meta.title;
    if (meta.author) item.author = meta.author;
    if (meta.thumbnail_url) item.thumbnail = meta.thumbnail_url;
    updateQueueRow(item);
  });
}

function cleanUrlLocal(raw: string): string {
  const trimmed = raw.trim().replace(/^['"`]+|['"`]+$/g, "");
  if (!trimmed) return "";
  const m = trimmed.match(/https?:\/\/[^\s'"`<>]+/);
  return m ? m[0].replace(/[)\]}>.,;'"]+$/, "") : trimmed;
}

function isPlaylistUrlLocal(url: string): boolean {
  const lower = url.toLowerCase();
  return lower.includes("list=") || lower.includes("/playlist");
}

async function pumpQueue() {
  if (!depsReady) {
    showToast("Backend tools are still syncing, please wait...");
    return;
  }
  const maxConc = Math.max(1, Math.min(10, config.general.max_concurrent || 10));
  const toStart: QueueItem[] = [];
  while (activeIds.size < maxConc) {
    const nextItem = queue.find((q) => q.status === "Queued");
    if (!nextItem) break;

    nextItem.status = "Resolving";
    nextItem.speed = "Starting...";
    nextItem.error = null;
    activeIds.add(nextItem.id);
    toStart.push(nextItem);
  }

  if (toStart.length > 0) {
    renderQueue();
    await Promise.all(
      toStart.map((item) =>
        invoke("start_download", {
          req: {
            id: item.id,
            link: item.link,
            path: item.path,
            preset: item.preset,
            quality: item.quality === "Audio" ? "N/A" : item.quality,
            is_single_tab: item.isSingleTab,
          },
          cfg: config,
        })
      )
    );
  } else {
    renderQueue();
  }
}

async function collectAndEnqueue(autoStart: boolean) {
  const rawLines: string[] = [];
  if (quickUrlInput.value.trim()) rawLines.push(quickUrlInput.value.trim());
  if (batchOpen && batchUrlsInput.value.trim()) {
    for (const l of batchUrlsInput.value.split(/\r?\n/)) {
      if (l.trim()) rawLines.push(l.trim());
    }
  }
  if (rawLines.length === 0) {
    if (batchOpen) batchUrlsInput.focus();
    else quickUrlInput.focus();
    showToast("Paste a video or playlist URL first");
    return;
  }

  if (rawLines.length === 1) {
    const cleaned = cleanUrlLocal(rawLines[0]);
    if (!cleaned) return;
    if (isPlaylistUrlLocal(cleaned) && !cleaned.includes("watch?")) {
      quickUrlInput.value = "";
      await handleFetchPlaylist(cleaned);
      return;
    }
    enqueueItem(cleaned, cleaned, true);
  } else {
    for (const raw of rawLines) {
      const cleaned = cleanUrlLocal(raw);
      if (cleaned) enqueueItem(cleaned, cleaned, true);
    }
  }

  quickUrlInput.value = "";
  batchUrlsInput.value = "";
  hidePreview();
  if (autoStart) {
    await pumpQueue();
  } else {
    renderQueue();
    showToast(`Added ${rawLines.length} item(s) to queue`);
  }
}

let previewTimer: number | undefined;
let lastPreviewUrl = "";

function hidePreview() {
  lastPreviewUrl = "";
  urlPreview.classList.add("hidden");
  btnPreviewPlaylist.classList.add("hidden");
}

function schedulePreview(raw: string) {
  clearTimeout(previewTimer);
  const cleaned = cleanUrlLocal(raw);
  if (!cleaned || (!cleaned.startsWith("http://") && !cleaned.startsWith("https://"))) {
    hidePreview();
    return;
  }
  if (cleaned === lastPreviewUrl) return;

  previewTimer = window.setTimeout(() => {
    lastPreviewUrl = cleaned;
    const hasPlaylist = isPlaylistUrlLocal(cleaned);
    btnPreviewPlaylist.classList.toggle("hidden", !hasPlaylist);

    void invoke<VideoMeta | null>("fetch_video_meta", { url: cleaned }).then((meta) => {
      if (cleanUrlLocal(quickUrlInput.value) !== cleaned) return;
      if (!meta) {
        if (hasPlaylist) {
          previewThumb.removeAttribute("src");
          previewTitle.textContent = "YouTube Playlist Link";
          previewAuthor.textContent = "Click Open Playlist to inspect & select tracks";
          urlPreview.classList.remove("hidden");
        } else {
          hidePreview();
        }
        return;
      }
      if (meta.thumbnail_url) previewThumb.src = meta.thumbnail_url;
      previewTitle.textContent = meta.title;
      previewAuthor.textContent = meta.author || "Ready to download";
      urlPreview.classList.remove("hidden");
    });
  }, 320);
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
  updatePlaylistDownloadBtn();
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
    playlistSubtitleEl.textContent = `· ${info.entries.length} videos`;
    playlistFilterInput.value = "";
    renderPlaylistTable();
    playlistEmpty.classList.add("hidden");
    playlistResultsCard.classList.remove("hidden");
    switchView("playlists");
  } catch (err) {
    showToast(`Playlist error: ${err}`);
  } finally {
    btnFetchPlaylist.disabled = false;
    btnFetchPlaylist.textContent = "Fetch Playlist";
  }
}

async function init() {
  appInfo = await invoke<AppInfo>("get_app_info");
  config = await invoke<AppConfig>("get_config");

  versionBadge.textContent = `v${appInfo.version}`;
  modeBadge.textContent = appInfo.portable ? "Portable" : "Installed";
  infoMode.textContent = appInfo.portable ? "Portable (data/)" : "Installed (AppData)";
  infoDataDir.textContent = appInfo.data_dir;
  infoBinDir.textContent = appInfo.bin_dir;

  outputPathInput.value = config.general.path;
  folderLabel.textContent = folderBaseName(config.general.path);

  setConcurrent.value = String(config.general.max_concurrent || 10);
  setGlobalArgs.value = config.general.global_args || "";
  setUpdateYtdlp.checked = config.general.update_ytdlp;
  setNoPlaylist.checked = config.general.no_playlist_single;
  setEmbedThumb.checked = config.general.embed_thumbnail;
  setEmbedSubs.checked = config.general.embed_subs;
  setEmbedChapters.checked = config.general.embed_chapters;
  setSponsorblock.checked = config.general.sponsorblock;
  setAria2c.checked = config.general.use_aria2c;
  setForceIpv4.checked = config.general.force_ipv4;

  const presetNames = Object.keys(config.presets);
  selectedPreset = presetNames[config.general.current_preset] || presetNames[0] || "best";

  presetSegmented.innerHTML =
    `<div class="seg-indicator"></div>` +
    presetNames
      .map(
        (name) =>
          `<button class="seg-btn ${name === selectedPreset ? "active" : ""}" data-preset="${escapeHtml(name)}">${escapeHtml(name)}</button>`
      )
      .join("");

  const moveSegIndicator = () => {
    const activeBtn = presetSegmented.querySelector(".seg-btn.active") as HTMLElement | null;
    const indicator = presetSegmented.querySelector(".seg-indicator") as HTMLElement | null;
    if (!activeBtn || !indicator) return;
    indicator.style.width = `${activeBtn.offsetWidth}px`;
    indicator.style.transform = `translateX(${activeBtn.offsetLeft - 2}px)`;
  };

  requestAnimationFrame(moveSegIndicator);
  window.addEventListener("resize", moveSegIndicator);

  presetSegmented.addEventListener("click", (e) => {
    const btn = (e.target as HTMLElement).closest(".seg-btn") as HTMLElement | null;
    if (!btn) return;
    selectedPreset = btn.dataset.preset || "best";
    presetSegmented.querySelectorAll(".seg-btn").forEach((b) => b.classList.toggle("active", b === btn));
    moveSegIndicator();
    updateQualityState();
    const idx = presetNames.indexOf(selectedPreset);
    if (idx !== -1) config.general.current_preset = idx;
    void invoke("save_config", { cfg: config });
  });

  selectedQuality = QUALITY_OPTIONS[config.general.current_quality] || "Best";

  const renderQualityMenu = () => {
    qualityMenu.innerHTML = QUALITY_OPTIONS.map(
      (q) =>
        `<button type="button" class="dropdown-opt ${q === selectedQuality ? "selected" : ""}" data-quality="${q}" role="option">${q}</button>`
    ).join("");
  };
  renderQualityMenu();

  qualityTrigger.addEventListener("click", (e) => {
    e.stopPropagation();
    if (qualityTrigger.disabled) return;
    const isOpen = !qualityMenu.classList.contains("hidden");
    qualityMenu.classList.toggle("hidden", isOpen);
    qualityTrigger.setAttribute("aria-expanded", String(!isOpen));
  });

  qualityMenu.addEventListener("click", (e) => {
    const opt = (e.target as HTMLElement).closest(".dropdown-opt") as HTMLElement | null;
    if (!opt) return;
    selectedQuality = opt.dataset.quality || "Best";
    qualityLabel.textContent = selectedQuality;
    renderQualityMenu();
    closeQualityMenu();
    const idx = QUALITY_OPTIONS.indexOf(selectedQuality);
    if (idx !== -1) {
      config.general.current_quality = idx;
      void invoke("save_config", { cfg: config });
    }
  });

  document.addEventListener("click", (e) => {
    if (!qualityDropdown.contains(e.target as Node)) closeQualityMenu();
  });

  updateQualityState();
  loadQueueState();
  renderQueue();

  await listen<DepStatusPayload>("dep-status", (event) => {
    setDepStatus(event.payload.state, event.payload.message, event.payload.progress);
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
    if (ev.title && ev.title !== item.link) item.title = ev.title;
    if (ev.error) item.error = ev.error;

    if (item.status === "Finished" || item.status === "ERROR" || item.status === "Cancelled" || item.status === "Paused") {
      activeIds.delete(item.id);
      updateQueueRow(item);
      void pumpQueue();
    } else {
      updateQueueRow(item);
    }
  });

  if (appInfo.dependencies_ready) setDepStatus("ready", "Ready");

  setTimeout(() => {
    void invoke("setup_dependencies", { updateYtdlp: config.general.update_ytdlp });
  }, 800);

  let latestUpdateUrl = "";
  const runUpdateCheck = async (manual: boolean) => {
    const info = await invoke<UpdateInfo | null>("check_app_update");
    if (!info) {
      if (manual) showToast("Could not reach GitHub Releases");
      return;
    }
    if (info.has_update) {
      latestUpdateUrl = info.download_url;
      updatePillText.textContent = `Update v${info.latest_version}`;
      btnAppUpdate.classList.remove("hidden");
      if (manual) {
        showToast(`Update v${info.latest_version} available — click Update in sidebar`);
      }
    } else if (manual) {
      showToast(`You're on the latest version (v${info.current_version})`);
    }
  };

  setTimeout(() => void runUpdateCheck(false), 2500);
  btnAppUpdate.addEventListener("click", () => {
    if (latestUpdateUrl) void invoke("open_url", { url: latestUpdateUrl });
  });
  document.getElementById("btn-check-update")!.addEventListener("click", () => {
    void runUpdateCheck(true);
  });
  document.getElementById("btn-repair-deps")!.addEventListener("click", () => {
    showToast("Checking & repairing tools...");
    void invoke("setup_dependencies", { updateYtdlp: true });
  });

  // Navigation
  document.querySelectorAll(".nav-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      const view = (btn as HTMLElement).dataset.view;
      if (view) switchView(view);
    });
  });

  // Queue Filter Tabs
  document.querySelectorAll(".ftab").forEach((tab) => {
    tab.addEventListener("click", () => {
      queueFilter = ((tab as HTMLElement).dataset.filter as typeof queueFilter) || "all";
      document.querySelectorAll(".ftab").forEach((t) => t.classList.toggle("active", t === tab));
      renderQueue();
    });
  });

  const pasteToInput = async () => {
    try {
      const text = await navigator.clipboard.readText();
      quickUrlInput.value = text;
      quickUrlInput.focus();
      schedulePreview(text);
    } catch {
      showToast("Clipboard access denied");
    }
  };

  // URL & Batch
  document.getElementById("btn-paste")!.addEventListener("click", () => void pasteToInput());
  quickUrlInput.addEventListener("input", () => schedulePreview(quickUrlInput.value));
  btnPreviewDismiss.addEventListener("click", hidePreview);
  btnPreviewPlaylist.addEventListener("click", () => {
    const cleaned = cleanUrlLocal(quickUrlInput.value);
    if (cleaned) {
      hidePreview();
      void handleFetchPlaylist(cleaned);
    }
  });

  // Global Ctrl+V on Downloads view
  document.addEventListener("keydown", (e) => {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "v") {
      const activeEl = document.activeElement;
      const isTyping = activeEl instanceof HTMLInputElement || activeEl instanceof HTMLTextAreaElement;
      const downloadsActive = document.getElementById("view-downloader")?.classList.contains("active");
      if (!isTyping && downloadsActive) {
        quickUrlInput.focus();
      }
    }
  });

  // Drag-and-drop URLs onto window
  const shellEl = document.querySelector(".shell")!;
  shellEl.addEventListener("dragover", (e) => {
    e.preventDefault();
    shellEl.classList.add("drag-over");
  });
  shellEl.addEventListener("dragleave", (e) => {
    if ((e as DragEvent).relatedTarget === null) shellEl.classList.remove("drag-over");
  });
  shellEl.addEventListener("drop", (e) => {
    e.preventDefault();
    shellEl.classList.remove("drag-over");
    const dt = (e as DragEvent).dataTransfer;
    const dropped = dt?.getData("text/uri-list") || dt?.getData("text/plain") || "";
    const cleaned = cleanUrlLocal(dropped);
    if (cleaned) {
      switchView("downloader");
      quickUrlInput.value = cleaned;
      schedulePreview(cleaned);
      showToast("Link loaded");
    }
  });

  btnBatchToggle.addEventListener("click", () => {
    batchOpen = !batchOpen;
    batchDrawer.classList.toggle("open", batchOpen);
    btnBatchToggle.classList.toggle("active", batchOpen);
    if (batchOpen) batchUrlsInput.focus();
  });

  btnDownloadNow.addEventListener("click", () => void collectAndEnqueue(true));
  document.getElementById("btn-queue-only")!.addEventListener("click", () => void collectAndEnqueue(false));
  quickUrlInput.addEventListener("keydown", (e) => {
    if (e.key === "Enter") void collectAndEnqueue(true);
  });

  btnStartQueued.addEventListener("click", () => void pumpQueue());
  btnRetryFailed.addEventListener("click", () => {
    let retried = 0;
    for (const item of queue) {
      if (item.status === "ERROR" || item.status === "Cancelled") {
        item.status = "Queued";
        item.progress = "0%";
        item.percentNum = 0;
        item.speed = "-";
        item.eta = "-";
        item.error = null;
        retried++;
      }
    }
    if (retried > 0) {
      void pumpQueue();
      showToast(`Retrying ${retried} failed item(s)`);
    }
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
  document.getElementById("btn-open-folder")!.addEventListener("click", () => {
    void invoke("open_folder", { path: outputPathInput.value });
  });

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

  queueListEl.addEventListener("click", (e) => {
    const errEl = (e.target as HTMLElement).closest(".row-error") as HTMLElement | null;
    if (errEl?.textContent) {
      void navigator.clipboard.writeText(errEl.textContent).then(() => {
        showToast("Error details copied to clipboard");
      });
      return;
    }

    const target = (e.target as HTMLElement).closest("button");
    if (!target) return;
    const act = target.dataset.act;
    if (act === "empty-paste") {
      void pasteToInput();
      return;
    }
    const id = Number(target.dataset.id);
    const item = queue.find((q) => q.id === id);
    if (!item) return;

    if (act === "pause") {
      void invoke("pause_download", { id });
    } else if (act === "stop") {
      void invoke("stop_download", { id });
    } else if (act === "resume") {
      item.status = "Queued";
      item.speed = "-";
      item.eta = "-";
      item.error = null;
      void pumpQueue();
    } else if (act === "folder") {
      void invoke("open_folder", { path: item.path });
    } else if (act === "retry") {
      item.status = "Queued";
      item.progress = "0%";
      item.percentNum = 0;
      item.speed = "-";
      item.eta = "-";
      item.error = null;
      void pumpQueue();
    } else if (act === "copy") {
      void navigator.clipboard.writeText(item.link).then(() => {
        showToast("URL copied to clipboard");
      });
    } else if (act === "remove") {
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
    updatePlaylistDownloadBtn();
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

  document.getElementById("btn-pl-download")!.addEventListener("click", async () => {
    let added = 0;
    for (const entry of currentPlaylistEntries) {
      if (selectedPlaylistUrls.has(entry.url)) {
        enqueueItem(entry.url, entry.title, false);
        added++;
      }
    }
    switchView("downloader");
    if (added > 0) {
      await pumpQueue();
      showToast(`Started ${added} playlist video(s)`);
    }
  });

  // Settings Save (auto-save toggles on change + explicit Save for inputs)
  const persistSettings = async (showMsg: boolean) => {
    config.general.max_concurrent = Math.max(1, Math.min(10, Number(setConcurrent.value) || 10));
    config.general.global_args = setGlobalArgs.value.trim();
    config.general.update_ytdlp = setUpdateYtdlp.checked;
    config.general.no_playlist_single = setNoPlaylist.checked;
    config.general.embed_thumbnail = setEmbedThumb.checked;
    config.general.embed_subs = setEmbedSubs.checked;
    config.general.embed_chapters = setEmbedChapters.checked;
    config.general.sponsorblock = setSponsorblock.checked;
    config.general.use_aria2c = setAria2c.checked;
    config.general.force_ipv4 = setForceIpv4.checked;
    await invoke("save_config", { cfg: config });
    if (showMsg) showToast("Settings saved");
  };

  for (const toggle of [
    setUpdateYtdlp,
    setNoPlaylist,
    setEmbedThumb,
    setEmbedSubs,
    setEmbedChapters,
    setSponsorblock,
    setAria2c,
    setForceIpv4,
  ]) {
    toggle.addEventListener("change", () => void persistSettings(true));
  }

  document.getElementById("btn-settings-save")!.addEventListener("click", () => {
    void persistSettings(true);
  });
}

void init();
