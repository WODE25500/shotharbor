const invoke = window.__TAURI__.core.invoke;
const chooseFolders = window.__TAURI__.dialog.open;
const listenProgress = window.__TAURI__.event.listen;

const messages = {
  en: {
    switchLanguage: "Switch language",
    brandEyebrow: "LOCAL MEDIA INTELLIGENCE",
    tagline: "Find the shot. Not just the file.",
    library: "Library",
    local: "Local",
    assets: "Assets",
    shots: "Shots",
    videoWindow: "Video window",
    seconds: "seconds",
    addFolders: "Add folders",
    indexHint:
      "Images and videos stay on this computer. The model downloads once on first use.",
    embeddingModel: "Embedding model",
    noModel: "No indexed model yet",
    searchEyebrow: "SEMANTIC SHOT SEARCH",
    searchTitle: "Describe the moment.",
    noUpload: "No upload",
    searchLabel: "Search your media",
    searchPlaceholder: "Blue stage lights, slow motion crowd, neon tunnel…",
    findShots: "Find shots",
    promptBlue: "Blue stage lights",
    promptCrowd: "Slow motion crowd",
    promptNeon: "Neon tunnel",
    promptCity: "City at night",
    statusReady: "Ready to search your local library.",
    matchesEyebrow: "MATCHING SHOTS",
    visualLibrary: "Your visual library",
    emptyTitle: "Search beyond filenames",
    emptyText:
      "Add a media folder, then describe colors, objects, motion, mood, or the story of a moment.",
    chooseFolders: "Choose media folders",
    preparingIndex: "Preparing library…",
    processingIndex: "Processing media",
    indexCompleteStage: "Index complete",
    indexFailedStage: "Index stopped",
    progressCurrent: "Current: {file}",
    progressCounts:
      "{completed} / {total} completed · {skipped} skipped · {failed} failed",
    progressAria: "Indexing progress",
    indexing:
      "Indexing local media. The model may download on first use…",
    searching: "Searching your local shots…",
    emptyQuery: "Describe the shot you want to find.",
    statsReady: "{count} searchable shots ready.",
    indexComplete:
      "Indexed {indexed} of {discovered} assets ({segments} segments) in {elapsed} ms.",
    resultsFound: "{count} matching shot(s) found.",
    noResults:
      "No matching shots yet. Try a different description or add folders.",
    resultCount: "{count} result(s)",
    still: "Still",
    openOriginal: "Open original",
    video: "video",
    image: "image",
    errorPrefix: "Error:",
  },
  zh: {
    switchLanguage: "切换语言",
    brandEyebrow: "本地媒体智能",
    tagline: "找到镜头，而不只是找到文件。",
    library: "素材库",
    local: "本地",
    assets: "素材",
    shots: "镜头",
    videoWindow: "视频时间窗",
    seconds: "秒",
    addFolders: "添加文件夹",
    indexHint:
      "图片和视频只保存在本机。模型会在首次使用时下载一次。",
    embeddingModel: "向量模型",
    noModel: "尚未索引模型",
    searchEyebrow: "语义镜头搜索",
    searchTitle: "描述你记得的瞬间。",
    noUpload: "不上传",
    searchLabel: "搜索本地媒体",
    searchPlaceholder: "蓝色舞台灯光、慢动作人群、霓虹隧道…",
    findShots: "查找镜头",
    promptBlue: "蓝色舞台灯光",
    promptCrowd: "慢动作人群",
    promptNeon: "霓虹隧道",
    promptCity: "夜晚城市远景",
    statusReady: "已准备好搜索本地素材库。",
    matchesEyebrow: "匹配镜头",
    visualLibrary: "你的视觉素材库",
    emptyTitle: "不止搜索文件名",
    emptyText:
      "添加素材文件夹，然后描述颜色、物体、动作、氛围或一个瞬间的故事。",
    chooseFolders: "选择素材文件夹",
    preparingIndex: "正在准备素材库…",
    processingIndex: "正在处理素材",
    indexCompleteStage: "索引完成",
    indexFailedStage: "索引已停止",
    progressCurrent: "正在处理：{file}",
    progressCounts: "已完成 {completed} / {total} · 跳过 {skipped} · 失败 {failed}",
    progressAria: "索引进度",
    indexing: "正在索引本地素材，首次运行可能需要下载模型…",
    searching: "正在本地镜头中搜索…",
    emptyQuery: "请描述你想找到的镜头。",
    statsReady: "{count} 个可搜索镜头已就绪。",
    indexComplete:
      "已索引 {indexed} / {discovered} 个素材（{segments} 个镜头），耗时 {elapsed} 毫秒。",
    resultsFound: "找到 {count} 个匹配镜头。",
    noResults: "暂无匹配镜头，请尝试其他描述或添加素材文件夹。",
    resultCount: "{count} 个结果",
    still: "静态图片",
    openOriginal: "打开原文件",
    video: "视频",
    image: "图片",
    errorPrefix: "错误：",
  },
};

const searchForm = document.querySelector("#search-form");
const searchInput = document.querySelector("#search-input");
const searchButton = document.querySelector("#search-button");
const indexButton = document.querySelector("#index-button");
const intervalInput = document.querySelector("#interval-input");
const statusRegion = document.querySelector("#status-region");
const statusText = document.querySelector("#status-text");
const resultsGrid = document.querySelector("#results-grid");
const emptyState = document.querySelector("#empty-state");
const resultCount = document.querySelector("#result-count");
const resultsHeading = document.querySelector("#results-heading");
const assetCount = document.querySelector("#asset-count");
const segmentCount = document.querySelector("#segment-count");
const modelName = document.querySelector("#model-name");
const languageToggle = document.querySelector("#language-toggle");
const indexProgressPanel = document.querySelector("#index-progress");
const indexProgressStage = document.querySelector("#index-progress-stage");
const indexProgressPercent = document.querySelector("#index-progress-percent");
const indexProgressBar = document.querySelector("#index-progress-bar");
const indexProgressCurrent = document.querySelector("#index-progress-current");
const indexProgressCounts = document.querySelector("#index-progress-counts");

let language = localStorage.getItem("shotharbor.language") === "zh" ? "zh" : "en";
let searchSequence = 0;
let currentStats = { assets: 0, segments: 0, models: [] };
let lastResults = null;
let lastQuery = "";
let statusState = { type: "key", key: "statusReady", params: {}, tone: "" };
let lastProgress = null;

init();

async function init() {
  bindEvents();
  applyLanguage();
  await refreshStats();
}

function bindEvents() {
  searchForm.addEventListener("submit", (event) => {
    event.preventDefault();
    runSearch(searchInput.value);
  });

  indexButton.addEventListener("click", addFolders);
  languageToggle.addEventListener("click", () => {
    language = language === "en" ? "zh" : "en";
    localStorage.setItem("shotharbor.language", language);
    applyLanguage();
  });

  document.querySelectorAll(".prompt-chip").forEach((button) => {
    button.addEventListener("click", () => {
      searchInput.value = button.dataset.query || "";
      runSearch(searchInput.value);
    });
  });
}

function t(key, params = {}) {
  let text = messages[language][key] ?? messages.en[key] ?? key;
  for (const [name, value] of Object.entries(params)) {
    text = text.replaceAll(`{${name}}`, formatNumber(value));
  }
  return text;
}

function formatNumber(value) {
  return Number(value).toLocaleString(language === "zh" ? "zh-CN" : "en-US");
}

function applyLanguage() {
  document.documentElement.lang = language === "zh" ? "zh-CN" : "en";
  document.title = language === "zh" ? "ShotHarbor - 本地镜头搜索" : "ShotHarbor";
  languageToggle.textContent = language === "en" ? "中文" : "English";
  languageToggle.setAttribute("aria-label", t("switchLanguage"));

  document.querySelectorAll("[data-i18n]").forEach((element) => {
    element.textContent = t(element.dataset.i18n);
  });
  document.querySelectorAll("[data-i18n-placeholder]").forEach((element) => {
    element.placeholder = t(element.dataset.i18nPlaceholder);
  });

  renderStats();
  renderStatus();
  renderProgress();
  if (lastResults !== null) {
    renderResults(lastResults, lastQuery);
  } else {
    resultsHeading.textContent = t("visualLibrary");
  }
}

async function refreshStats() {
  try {
    currentStats = await invoke("get_stats");
    renderStats();
    if (currentStats.segments > 0) {
      showStatus("statsReady", { count: currentStats.segments }, "success");
    }
  } catch (error) {
    showError(error);
  }
}

function renderStats() {
  assetCount.textContent = formatNumber(currentStats.assets);
  segmentCount.textContent = formatNumber(currentStats.segments);
  modelName.textContent = currentStats.models[0] || t("noModel");
}

async function addFolders() {
  let unlisten = null;
  try {
    const selection = await chooseFolders({
      directory: true,
      multiple: true,
      title: t("chooseFolders"),
    });
    const paths = Array.isArray(selection)
      ? selection
      : selection
        ? [selection]
        : [];
    if (paths.length === 0) {
      return;
    }

    const interval = clampInterval(Number(intervalInput.value));
    intervalInput.value = String(interval);
    indexButton.disabled = true;
    lastProgress = null;
    indexProgressPanel.classList.remove("hidden");
    renderProgress();
    showStatus("indexing", {}, "loading");
    unlisten = await listenProgress("index-progress", (event) => {
      lastProgress = event.payload;
      renderProgress();
    });
    const report = await invoke("index_paths", { paths, interval });
    await refreshStats();
    showStatus(
      "indexComplete",
      {
        indexed: report.assetsIndexed,
        discovered: report.assetsDiscovered,
        segments: report.segmentsIndexed,
        elapsed: report.elapsedMs,
      },
      "success",
    );
  } catch (error) {
    if (lastProgress) {
      lastProgress.failedStage = true;
      renderProgress();
    }
    showError(error);
  } finally {
    if (unlisten) {
      unlisten();
    }
    indexButton.disabled = false;
  }
}

async function runSearch(rawQuery) {
  const query = rawQuery.trim();
  if (!query) {
    searchInput.focus();
    showStatus("emptyQuery", {}, "error");
    return;
  }

  const sequence = ++searchSequence;
  searchButton.disabled = true;
  showStatus("searching", {}, "loading");
  try {
    const results = await invoke("search", { query, limit: 24 });
    if (sequence !== searchSequence) {
      return;
    }
    lastResults = results;
    lastQuery = query;
    renderResults(results, query);
    if (results.length === 0) {
      showStatus("noResults");
    } else {
      showStatus("resultsFound", { count: results.length }, "success");
    }
  } catch (error) {
    if (sequence === searchSequence) {
      showError(error);
    }
  } finally {
    if (sequence === searchSequence) {
      searchButton.disabled = false;
    }
  }
}

function renderResults(results, query) {
  resultsGrid.replaceChildren();
  resultCount.textContent =
    results.length > 0 ? t("resultCount", { count: results.length }) : "";
  resultsHeading.textContent = query || t("visualLibrary");

  if (results.length === 0) {
    emptyState.classList.remove("hidden");
    return;
  }
  emptyState.classList.add("hidden");

  const fragment = document.createDocumentFragment();
  for (const result of results) {
    fragment.append(createResultCard(result));
  }
  resultsGrid.append(fragment);
}

function createResultCard(result) {
  const article = document.createElement("article");
  article.className = "result-card";

  const preview = document.createElement("div");
  preview.className = "result-preview";
  if (result.frameDataUrl) {
    const image = document.createElement("img");
    image.src = result.frameDataUrl;
    image.alt = `${result.fileName} - ${formatRange(result)}`;
    image.loading = "lazy";
    preview.append(image);
  }

  const score = document.createElement("span");
  score.className = "score-badge";
  score.textContent = result.score.toFixed(3);
  preview.append(score);

  const body = document.createElement("div");
  body.className = "result-body";

  const meta = document.createElement("div");
  meta.className = "result-meta";
  const kind = document.createElement("span");
  kind.textContent = t(result.kind);
  const time = document.createElement("span");
  time.className = "result-time";
  time.textContent = formatRange(result);
  meta.append(kind, time);

  const name = document.createElement("h4");
  name.className = "result-name";
  name.title = result.fileName;
  name.textContent = result.fileName;

  const path = document.createElement("p");
  path.className = "result-path";
  path.textContent = result.assetPath;

  const openButton = document.createElement("button");
  openButton.type = "button";
  openButton.className = "open-result";
  openButton.textContent = t("openOriginal");
  openButton.addEventListener("click", async () => {
    openButton.disabled = true;
    try {
      await invoke("open_asset", { path: result.assetPath });
    } catch (error) {
      showError(error);
    } finally {
      openButton.disabled = false;
    }
  });

  body.append(meta, name, path, openButton);
  article.append(preview, body);
  return article;
}

function formatRange(result) {
  if (result.kind === "image") {
    return t("still");
  }
  return `${formatTime(result.startMs)} – ${formatTime(result.endMs)}`;
}

function formatTime(milliseconds) {
  const totalSeconds = Math.floor(milliseconds / 1000);
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = totalSeconds % 60;
  return `${String(minutes).padStart(2, "0")}:${String(seconds).padStart(2, "0")}`;
}

function clampInterval(value) {
  if (!Number.isFinite(value)) {
    return 4;
  }
  return Math.max(1, Math.min(60, Math.round(value)));
}

function renderProgress() {
  if (!lastProgress) {
    indexProgressStage.textContent = t("preparingIndex");
    indexProgressPercent.textContent = "0%";
    indexProgressBar.value = 0;
    indexProgressCurrent.textContent = "";
    indexProgressCounts.textContent = "";
    indexProgressBar.setAttribute("aria-label", t("progressAria"));
    return;
  }

  const total = Number(lastProgress.total || 0);
  const completed = Number(lastProgress.completed || 0);
  const currentFraction =
    lastProgress.currentSegmentTotal > 0
      ? Number(lastProgress.currentSegment) /
        Number(lastProgress.currentSegmentTotal)
      : 0;
  const fraction = total > 0 ? (completed + currentFraction) / total : 0;
  const percent = Math.max(0, Math.min(100, Math.round(fraction * 100)));
  const isComplete = total > 0 && completed >= total;

  indexProgressStage.textContent = lastProgress.failedStage
    ? t("indexFailedStage")
    : isComplete
      ? t("indexCompleteStage")
      : lastProgress.currentPath
        ? t("processingIndex")
        : t("preparingIndex");
  indexProgressPercent.textContent = `${percent}%`;
  indexProgressBar.value = percent;
  indexProgressBar.setAttribute("aria-label", t("progressAria"));
  indexProgressCurrent.textContent = lastProgress.currentPath
    ? t("progressCurrent", { file: baseName(lastProgress.currentPath) })
    : "";
  indexProgressCounts.textContent = total
    ? t("progressCounts", {
        completed,
        total,
        skipped: lastProgress.skipped || 0,
        failed: lastProgress.failed || 0,
      })
    : "";
}

function baseName(path) {
  const normalized = String(path).replaceAll("\\", "/");
  return normalized.slice(normalized.lastIndexOf("/") + 1);
}

function showStatus(key, params = {}, tone = "") {
  statusState = { type: "key", key, params, tone };
  renderStatus();
}

function showError(error) {
  statusState = { type: "error", detail: String(error) };
  renderStatus();
}

function renderStatus() {
  if (statusState.type === "error") {
    statusRegion.className = "status-region error";
    statusText.textContent = `${t("errorPrefix")} ${statusState.detail}`;
    return;
  }
  statusRegion.className = `status-region${
    statusState.tone ? ` ${statusState.tone}` : ""
  }`;
  statusText.textContent = t(statusState.key, statusState.params);
}
