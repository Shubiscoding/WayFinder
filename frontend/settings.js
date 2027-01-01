// settings.js — Complete Logic for WayFinder Settings Window (Phases 2, 3, 4).

const { invoke } = window.__TAURI__?.core || {};
const tauriListen = window.__TAURI__?.event?.listen;

// ---------------------------------------------------------------------------
// Extension Presets
// ---------------------------------------------------------------------------

const PRESETS = {
    documents: ['doc', 'docx', 'pdf', 'txt', 'rtf', 'odt', 'xlsx', 'csv', 'pptx', 'md'],
    images: ['png', 'jpg', 'jpeg', 'gif', 'webp', 'bmp', 'svg', 'ico', 'tiff'],
    code: ['rs', 'js', 'ts', 'html', 'css', 'py', 'json', 'c', 'cpp', 'h', 'go', 'java'],
    archives: ['zip', 'tar', 'gz', '7z', 'rar', 'bz2'],
    executables: ['exe', 'msi', 'bat', 'cmd', 'ps1'],
};

// ---------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------

let savedConfig = null;
let draftConfig = null;
let appliedCrawlerConfig = null;
let pendingCrawlerConfig = null;
let activePage = 'animations';
let isDirty = false;
let isSaving = false;
let feedbackTimer = null;

const reduceMotionQuery = window.matchMedia('(prefers-reduced-motion: reduce)');

// ---------------------------------------------------------------------------
// DOM Elements
// ---------------------------------------------------------------------------

const navButtons = document.querySelectorAll('.nav-item');
const sections = document.querySelectorAll('.settings-section');

// Bottom bar
const unsavedBadge = document.getElementById('unsaved-badge');
const feedbackMsg = document.getElementById('feedback-msg');
const btnSave = document.getElementById('btn-save');
const btnResetSection = document.getElementById('btn-reset-section');
const btnResetAll = document.getElementById('btn-reset-all');

// Animations Controls
const animEnabled = document.getElementById('anim-enabled');
const animDurationNum = document.getElementById('anim-duration-num');
const animDurationRange = document.getElementById('anim-duration-range');
const animStaggerNum = document.getElementById('anim-stagger-num');
const animStaggerRange = document.getElementById('anim-stagger-range');
const animEasing = document.getElementById('anim-easing');
const animLoadingNum = document.getElementById('anim-loading-num');
const animLoadingRange = document.getElementById('anim-loading-range');

// Preview Box
const previewStage = document.getElementById('preview-viewport');
const previewResults = document.getElementById('preview-results-list');
const btnReplayPreview = document.getElementById('btn-replay-preview');

// Crawler Controls
const crawlerReindexBar = document.getElementById('crawler-reindex-bar');
const btnApplyReindex = document.getElementById('btn-apply-reindex');
const btnAddRoot = document.getElementById('btn-add-root');
const rootsList = document.getElementById('roots-list');
const includeExtsChips = document.getElementById('include-exts-chips');
const inputAddIncludeExt = document.getElementById('input-add-include-ext');
const btnAddIncludeExt = document.getElementById('btn-add-include-ext');
const excludeExtsChips = document.getElementById('exclude-exts-chips');
const inputAddExcludeExt = document.getElementById('input-add-exclude-ext');
const btnAddExcludeExt = document.getElementById('btn-add-exclude-ext');
const excludeDirsChips = document.getElementById('exclude-dirs-chips');
const inputAddExcludeDir = document.getElementById('input-add-exclude-dir');
const btnAddExcludeDir = document.getElementById('btn-add-exclude-dir');
const crawlerIncludeHidden = document.getElementById('crawler-include-hidden');
const crawlerFollowSymlinks = document.getElementById('crawler-follow-symlinks');
const crawlerWatcherEnabled = document.getElementById('crawler-watcher-enabled');
const crawlerMaxDepth = document.getElementById('crawler-max-depth');

// General Controls
const genHotkey = document.getElementById('gen-hotkey');
const hotkeyRestartBadge = document.getElementById('hotkey-restart-badge');
const genAutostart = document.getElementById('gen-autostart');
const genHideOnBlur = document.getElementById('gen-hide-on-blur');
const genMaxResultsNum = document.getElementById('gen-max-results-num');
const genMaxResultsRange = document.getElementById('gen-max-results-range');

// About Stats
const statEntries = document.getElementById('stat-entries');
const statSize = document.getElementById('stat-size');
const statSync = document.getElementById('stat-sync');
const statConfigPath = document.getElementById('stat-config-path');
const btnOpenConfig = document.getElementById('btn-open-config');
const btnRebuildIndex = document.getElementById('btn-rebuild-index');

// Confirmation Modal
const confirmModal = document.getElementById('confirm-modal');
const modalTitle = document.getElementById('modal-title');
const modalDesc = document.getElementById('modal-desc');
const modalCancel = document.getElementById('modal-cancel');
const modalConfirm = document.getElementById('modal-confirm');
let pendingConfirmAction = null;

// ---------------------------------------------------------------------------
// Navigation / Routing
// ---------------------------------------------------------------------------

function setPage(pageName) {
    activePage = pageName;
    window.location.hash = `#${pageName}`;

    navButtons.forEach((btn) => {
        btn.classList.toggle('active', btn.dataset.page === pageName);
    });

    sections.forEach((sec) => {
        sec.hidden = sec.dataset.page !== pageName;
    });

    btnResetSection.hidden = pageName === 'about';

    if (pageName === 'about') {
        loadAboutStats();
    } else if (pageName === 'animations') {
        replayPreview();
    }
}

navButtons.forEach((btn) => {
    btn.addEventListener('click', () => {
        setPage(btn.dataset.page);
    });
});

window.addEventListener('hashchange', () => {
    const raw = window.location.hash.replace('#', '').trim();
    if (raw && ['animations', 'crawler', 'general', 'about'].includes(raw)) {
        if (activePage !== raw) setPage(raw);
    }
});

// ---------------------------------------------------------------------------
// Change Tracking & Feedback
// ---------------------------------------------------------------------------

function setFeedback(msg, isError = false) {
    if (!feedbackMsg) return;
    feedbackMsg.textContent = msg;
    feedbackMsg.classList.toggle('error', isError);
    clearTimeout(feedbackTimer);
    // Errors stay visible until the next user action (conventions.md Settings exception).
    if (!isError) {
        feedbackTimer = setTimeout(() => {
            feedbackMsg.textContent = '';
        }, 4000);
    }
}

function syncAllControls() {
    syncAnimationControls();
    syncCrawlerControls();
    syncGeneralControls();
    checkDirty();
}

function checkDirty() {
    if (!savedConfig || !draftConfig) return;
    const cleanSaved = JSON.stringify(savedConfig);
    const cleanDraft = JSON.stringify(draftConfig);
    isDirty = cleanSaved !== cleanDraft;
    unsavedBadge.hidden = !isDirty;

    // Show reindex bar whenever draft crawler settings differ from what the index last applied
    const crawlerBaseline = appliedCrawlerConfig || savedConfig.crawler;
    const crawlerNeedsReindex = JSON.stringify(crawlerBaseline) !== JSON.stringify(draftConfig.crawler);
    if (crawlerReindexBar) {
        crawlerReindexBar.hidden = !crawlerNeedsReindex;
    }

    // Check if hotkey changed
    if (hotkeyRestartBadge && genHotkey) {
        hotkeyRestartBadge.hidden = draftConfig.general.hotkey === savedConfig.general.hotkey;
    }
}

function reconcileDraftAfterSave(submitted, returned) {
    let hadConcurrentEdits = false;
    const nextDraft = JSON.parse(JSON.stringify(returned));

    for (const section of ['crawler', 'animations', 'general']) {
        if (!draftConfig?.[section] || !submitted?.[section] || !nextDraft?.[section]) continue;
        for (const key of Object.keys(draftConfig[section])) {
            if (JSON.stringify(draftConfig[section][key]) !== JSON.stringify(submitted[section][key])) {
                nextDraft[section][key] = JSON.parse(JSON.stringify(draftConfig[section][key]));
                hadConcurrentEdits = true;
            }
        }
    }

    draftConfig = nextDraft;
    return hadConcurrentEdits;
}

// ---------------------------------------------------------------------------
// Animations Page Logic & Preview
// ---------------------------------------------------------------------------

function updatePreviewStyles() {
    if (!previewStage || !draftConfig?.animations) return;
    const anim = draftConfig.animations;
    if (!anim.enabled || reduceMotionQuery.matches) {
        previewStage.style.setProperty('--preview-duration', '0ms');
        previewStage.style.setProperty('--preview-stagger', '0ms');
        previewStage.style.setProperty('--preview-easing', 'linear');
    } else {
        previewStage.style.setProperty('--preview-duration', `${anim.duration_ms}ms`);
        previewStage.style.setProperty('--preview-stagger', `${anim.stagger_ms}ms`);
        previewStage.style.setProperty('--preview-easing', anim.easing || 'ease-out');
    }
}

function replayPreview() {
    if (!previewResults) return;
    updatePreviewStyles();
    previewResults.classList.remove('animating');
    void previewResults.offsetWidth; // force DOM reflow
    previewResults.classList.add('animating');
}

btnReplayPreview?.addEventListener('click', replayPreview);

function syncAnimationControls() {
    if (!draftConfig?.animations) return;
    const a = draftConfig.animations;

    animEnabled.checked = Boolean(a.enabled);
    animDurationNum.value = a.duration_ms;
    animDurationRange.value = a.duration_ms;
    animStaggerNum.value = a.stagger_ms;
    animStaggerRange.value = a.stagger_ms;
    animEasing.value = a.easing;
    animLoadingNum.value = a.min_loading_screen_ms;
    animLoadingRange.value = a.min_loading_screen_ms;

    updatePreviewStyles();
}

function bindPair(numInput, rangeInput, onValueChange) {
    const min = numInput.min !== '' ? parseInt(numInput.min, 10) : -Infinity;
    const max = numInput.max !== '' ? parseInt(numInput.max, 10) : Infinity;

    const clamp = (val) => Math.max(min, Math.min(max, val));

    numInput.addEventListener('input', () => {
        const val = parseInt(numInput.value, 10);
        if (!isNaN(val)) {
            const clamped = clamp(val);
            numInput.value = clamped;
            rangeInput.value = clamped;
            onValueChange(clamped);
        }
    });

    numInput.addEventListener('blur', () => {
        const val = parseInt(numInput.value, 10);
        const clamped = isNaN(val) ? clamp(parseInt(rangeInput.value, 10) || 0) : clamp(val);
        numInput.value = clamped;
        rangeInput.value = clamped;
        onValueChange(clamped);
    });

    rangeInput.addEventListener('input', () => {
        const clamped = clamp(parseInt(rangeInput.value, 10));
        numInput.value = clamped;
        rangeInput.value = clamped;
        onValueChange(clamped);
    });
}

animEnabled.addEventListener('change', () => {
    draftConfig.animations.enabled = animEnabled.checked;
    checkDirty();
    replayPreview();
});

bindPair(animDurationNum, animDurationRange, (val) => {
    draftConfig.animations.duration_ms = Math.max(0, Math.min(2000, val));
    checkDirty();
    replayPreview();
});

bindPair(animStaggerNum, animStaggerRange, (val) => {
    draftConfig.animations.stagger_ms = Math.max(0, Math.min(200, val));
    checkDirty();
    replayPreview();
});

animEasing.addEventListener('change', () => {
    draftConfig.animations.easing = animEasing.value;
    checkDirty();
    replayPreview();
});

bindPair(animLoadingNum, animLoadingRange, (val) => {
    draftConfig.animations.min_loading_screen_ms = Math.max(0, Math.min(3000, val));
    checkDirty();
});

// ---------------------------------------------------------------------------
// Crawler Page Logic (Phase 3)
// ---------------------------------------------------------------------------

function renderRoots() {
    if (!rootsList || !draftConfig?.crawler) return;
    rootsList.replaceChildren();

    const roots = draftConfig.crawler.roots || [];
    if (roots.length === 0) {
        const emptyDiv = document.createElement('div');
        emptyDiv.className = 'root-row';
        const emptySpan = document.createElement('span');
        emptySpan.className = 'root-path root-path-muted';
        emptySpan.textContent = 'Default: User Home Folder (%USERPROFILE%)';
        emptyDiv.append(emptySpan);
        rootsList.append(emptyDiv);
        return;
    }

    roots.forEach((rootPath, i) => {
        const row = document.createElement('div');
        row.className = 'root-row';

        const label = document.createElement('span');
        label.className = 'root-path';
        label.textContent = rootPath;

        const btnRemove = document.createElement('button');
        btnRemove.type = 'button';
        btnRemove.className = 'btn small danger';
        btnRemove.textContent = 'Remove';
        btnRemove.addEventListener('click', () => {
            draftConfig.crawler.roots.splice(i, 1);
            renderRoots();
            checkDirty();
        });

        row.append(label, btnRemove);
        rootsList.append(row);
    });
}

function renderChips(container, items, onRemove) {
    if (!container) return;
    container.replaceChildren();

    items.forEach((item, i) => {
        const chip = document.createElement('span');
        chip.className = 'chip-item';
        chip.textContent = item;

        const btnDel = document.createElement('button');
        btnDel.type = 'button';
        btnDel.className = 'chip-remove';
        btnDel.textContent = '×';
        btnDel.addEventListener('click', () => onRemove(i));

        chip.append(btnDel);
        container.append(chip);
    });
}

function bindChipList(container, listKey) {
    const list = draftConfig?.crawler?.[listKey] || [];
    renderChips(container, list, (idx) => {
        const currentList = draftConfig?.crawler?.[listKey];
        if (!currentList) return;
        currentList.splice(idx, 1);
        bindChipList(container, listKey);
        checkDirty();
    });
}

function syncCrawlerControls() {
    if (!draftConfig?.crawler) return;
    const c = draftConfig.crawler;

    renderRoots();
    bindChipList(includeExtsChips, 'include_extensions');
    bindChipList(excludeExtsChips, 'exclude_extensions');
    bindChipList(excludeDirsChips, 'exclude_dirs');

    crawlerIncludeHidden.checked = Boolean(c.include_hidden);
    crawlerFollowSymlinks.checked = Boolean(c.follow_symlinks);
    crawlerWatcherEnabled.checked = Boolean(c.watcher_enabled);
    crawlerMaxDepth.value = c.max_depth !== null && c.max_depth !== undefined ? c.max_depth : '';
}

// Add folder picker
btnAddRoot?.addEventListener('click', async () => {
    if (!invoke) return;
    try {
        const chosen = await invoke('pick_folder');
        if (chosen) {
            if (!draftConfig.crawler.roots) draftConfig.crawler.roots = [];
            if (!draftConfig.crawler.roots.includes(chosen)) {
                draftConfig.crawler.roots.push(chosen);
                renderRoots();
                checkDirty();
            }
        }
    } catch (err) {
        setFeedback(`Folder picker error: ${err}`, true);
    }
});

// Extension Presets
document.querySelectorAll('.btn-preset').forEach((btn) => {
    btn.addEventListener('click', () => {
        const presetKey = btn.dataset.preset;
        if (presetKey === 'clear-include') {
            draftConfig.crawler.include_extensions = [];
        } else if (PRESETS[presetKey]) {
            const current = new Set(draftConfig.crawler.include_extensions || []);
            PRESETS[presetKey].forEach((ext) => current.add(ext.toLowerCase()));
            draftConfig.crawler.include_extensions = Array.from(current);
        }
        syncCrawlerControls();
        checkDirty();
    });
});

// Chip Add Handlers
function addCleanChip(inputEl, listKey, isExtension = false) {
    const targetList = draftConfig?.crawler?.[listKey];
    if (!targetList) return;
    let val = inputEl.value.trim();
    if (isExtension) val = val.replace(/^\.+/, '').toLowerCase();
    if (!val) return;
    if (!targetList.includes(val)) {
        targetList.push(val);
        inputEl.value = '';
        syncCrawlerControls();
        checkDirty();
    }
}

function bindChipAdder(btnEl, inputEl, listKey, isExtension = false) {
    const submit = () => addCleanChip(inputEl, listKey, isExtension);
    btnEl?.addEventListener('click', submit);
    inputEl?.addEventListener('keydown', (e) => {
        if (e.key === 'Enter') submit();
    });
}

bindChipAdder(btnAddIncludeExt, inputAddIncludeExt, 'include_extensions', true);
bindChipAdder(btnAddExcludeExt, inputAddExcludeExt, 'exclude_extensions', true);
bindChipAdder(btnAddExcludeDir, inputAddExcludeDir, 'exclude_dirs', false);

crawlerIncludeHidden?.addEventListener('change', () => {
    draftConfig.crawler.include_hidden = crawlerIncludeHidden.checked;
    checkDirty();
});

crawlerFollowSymlinks?.addEventListener('change', () => {
    draftConfig.crawler.follow_symlinks = crawlerFollowSymlinks.checked;
    checkDirty();
});

crawlerWatcherEnabled?.addEventListener('change', () => {
    draftConfig.crawler.watcher_enabled = crawlerWatcherEnabled.checked;
    checkDirty();
});

crawlerMaxDepth?.addEventListener('input', () => {
    const val = parseInt(crawlerMaxDepth.value, 10);
    draftConfig.crawler.max_depth = !isNaN(val) && val > 0 ? val : null;
    checkDirty();
});

btnApplyReindex?.addEventListener('click', () =>
    withSaveLock(async () => {
        const submitted = JSON.parse(JSON.stringify(draftConfig));
        try {
            const updated = await invoke('set_config', { patch: submitted });
            savedConfig = JSON.parse(JSON.stringify(updated));
            const hadConcurrentEdits = reconcileDraftAfterSave(submitted, updated);
            if (!hadConcurrentEdits) {
                syncAllControls();
            } else {
                checkDirty();
            }

            pendingCrawlerConfig = JSON.parse(JSON.stringify(updated.crawler));
            await invoke('reindex_crawler');
            setFeedback('Crawler settings applied. Reindexing started in background.');
        } catch (err) {
            pendingCrawlerConfig = null;
            checkDirty();
            setFeedback(`Reindex error: ${err}`, true);
        }
    })
);

// ---------------------------------------------------------------------------
// General Page Logic (Phase 4)
// ---------------------------------------------------------------------------

function syncGeneralControls() {
    if (!draftConfig?.general) return;
    const g = draftConfig.general;

    genHotkey.value = g.hotkey || '';
    genAutostart.checked = Boolean(g.autostart);
    genHideOnBlur.checked = Boolean(g.hide_on_blur);
    genMaxResultsNum.value = g.max_results;
    genMaxResultsRange.value = g.max_results;

    if (hotkeyRestartBadge) {
        hotkeyRestartBadge.hidden = g.hotkey === savedConfig?.general?.hotkey;
    }
}

genHotkey?.addEventListener('input', () => {
    draftConfig.general.hotkey = genHotkey.value.trim();
    checkDirty();
});

genAutostart?.addEventListener('change', () => {
    draftConfig.general.autostart = genAutostart.checked;
    checkDirty();
});

genHideOnBlur?.addEventListener('change', () => {
    draftConfig.general.hide_on_blur = genHideOnBlur.checked;
    checkDirty();
});

bindPair(genMaxResultsNum, genMaxResultsRange, (val) => {
    draftConfig.general.max_results = Math.max(1, Math.min(10, val));
    checkDirty();
});

// ---------------------------------------------------------------------------
// About Page Logic
// ---------------------------------------------------------------------------

function formatBytes(bytes) {
    if (!bytes || bytes === 0) return '0 B';
    const k = 1024;
    const sizes = ['B', 'KB', 'MB', 'GB'];
    const i = Math.floor(Math.log(bytes) / Math.log(k));
    return `${(bytes / Math.pow(k, i)).toFixed(1)} ${sizes[i]}`;
}

async function loadAboutStats() {
    if (!invoke) return;
    try {
        const stats = await invoke('get_index_stats');
        statEntries.textContent = (stats.entry_count ?? 0).toLocaleString();
        statSize.textContent = formatBytes(stats.db_size_bytes);
        statSync.textContent = stats.last_sync_time || 'Ready';
        statConfigPath.value = stats.config_path || '';
    } catch (err) {
        console.error('Failed to load index stats:', err);
        statSync.textContent = 'Unavailable';
    }
}

btnOpenConfig?.addEventListener('click', () => {
    if (invoke) {
        invoke('open_config').catch((err) => {
            setFeedback(`Could not open file: ${err}`, true);
        });
    }
});

btnRebuildIndex?.addEventListener('click', () => {
    showConfirm(
        'Rebuild Search Index',
        'Are you sure you want to rebuild the entire search index? All cached records will be cleared and your configured roots rescanned.',
        async () => {
            try {
                pendingCrawlerConfig = savedConfig?.crawler
                    ? JSON.parse(JSON.stringify(savedConfig.crawler))
                    : null;
                await invoke('rebuild_index');
                setFeedback('Index rebuild started in background.');
                await loadAboutStats();
            } catch (err) {
                pendingCrawlerConfig = null;
                setFeedback(`Rebuild error: ${err}`, true);
            }
        }
    );
});

// ---------------------------------------------------------------------------
// Confirmation Modal
// ---------------------------------------------------------------------------

function showConfirm(title, desc, onConfirm) {
    modalTitle.textContent = title;
    modalDesc.textContent = desc;
    pendingConfirmAction = onConfirm;
    confirmModal.hidden = false;
    modalConfirm.focus();
}

modalCancel.addEventListener('click', () => {
    confirmModal.hidden = true;
    pendingConfirmAction = null;
});

modalConfirm.addEventListener('click', async () => {
    confirmModal.hidden = true;
    if (pendingConfirmAction) {
        const action = pendingConfirmAction;
        pendingConfirmAction = null;
        await action();
    }
});

// ---------------------------------------------------------------------------
// Save & Reset Handlers
// ---------------------------------------------------------------------------

async function withSaveLock(fn) {
    if (!invoke || isSaving) return;
    isSaving = true;
    btnSave.disabled = true;
    if (btnApplyReindex) btnApplyReindex.disabled = true;
    try {
        await fn();
    } finally {
        isSaving = false;
        btnSave.disabled = false;
        if (btnApplyReindex) btnApplyReindex.disabled = false;
    }
}

async function runReset(section, successMessage) {
    await withSaveLock(async () => {
        try {
            const updated = await invoke('reset_config', { section });
            savedConfig = JSON.parse(JSON.stringify(updated));
            draftConfig = JSON.parse(JSON.stringify(updated));
            if (section === 'crawler' || section === null) {
                pendingCrawlerConfig = null;
                appliedCrawlerConfig = JSON.parse(JSON.stringify(updated.crawler));
            }
            syncAllControls();
            setFeedback(successMessage);
        } catch (err) {
            setFeedback(`Reset error: ${err}`, true);
        }
    });
}

btnSave.addEventListener('click', () =>
    withSaveLock(async () => {
        const submitted = JSON.parse(JSON.stringify(draftConfig));
        try {
            const updated = await invoke('set_config', { patch: submitted });
            savedConfig = JSON.parse(JSON.stringify(updated));
            const hadConcurrentEdits = reconcileDraftAfterSave(submitted, updated);
            if (!hadConcurrentEdits) {
                syncAllControls();
            } else {
                checkDirty();
            }
            setFeedback('Settings saved successfully.');
        } catch (err) {
            setFeedback(`Save error: ${err}`, true);
        }
    })
);

btnResetSection.addEventListener('click', () => {
    if (activePage === 'about') return;
    runReset(activePage, `Reset ${activePage} section to defaults.`);
});

btnResetAll.addEventListener('click', () => {
    if (isSaving) return;
    showConfirm(
        'Reset All Settings',
        'Reset all settings (Crawler, Animations, and General) back to factory defaults?',
        () => runReset(null, 'All settings reset to defaults.')
    );
});

// ---------------------------------------------------------------------------
// Initialization
// ---------------------------------------------------------------------------

async function initSettings() {
    const initialHash = window.location.hash.replace('#', '').trim();
    if (initialHash && ['animations', 'crawler', 'general', 'about'].includes(initialHash)) {
        activePage = initialHash;
    } else {
        activePage = 'animations';
    }

    if (invoke) {
        try {
            const cfg = await invoke('get_config');
            savedConfig = JSON.parse(JSON.stringify(cfg));
            draftConfig = JSON.parse(JSON.stringify(cfg));
            appliedCrawlerConfig = JSON.parse(JSON.stringify(cfg.crawler));
            syncAllControls();
        } catch (err) {
            setFeedback(`Could not load configuration: ${err}`, true);
        }
    }

    setPage(activePage);

    if (tauriListen) {
        tauriListen('config-changed', (event) => {
            const updated = event.payload;
            if (!isDirty && !isSaving) {
                savedConfig = JSON.parse(JSON.stringify(updated));
                draftConfig = JSON.parse(JSON.stringify(updated));
                syncAllControls();
            }
        });

        tauriListen('config-warning', (event) => {
            if (event.payload) {
                setFeedback(String(event.payload), true);
            }
        });

        tauriListen('sync-complete', (event) => {
            const payload = event.payload;
            if (!payload?.error && pendingCrawlerConfig) {
                appliedCrawlerConfig = pendingCrawlerConfig;
                pendingCrawlerConfig = null;
                checkDirty();
                setFeedback('Index sync complete.');
            } else if (payload?.error) {
                pendingCrawlerConfig = null;
                checkDirty();
                setFeedback(`Index sync failed: ${payload.error}`, true);
            }
        });
    }
}

initSettings();
