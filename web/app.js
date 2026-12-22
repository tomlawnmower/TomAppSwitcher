// TomAppSwitcher — Frontend Switcher & Editor Logic

const H = window.SwitcherHelpers;

async function invoke(cmd, args) {
  if (window.__TAURI__) {
    if (window.__TAURI__.core && typeof window.__TAURI__.core.invoke === 'function') {
      return await window.__TAURI__.core.invoke(cmd, args);
    }
    if (typeof window.__TAURI__.invoke === 'function') {
      return await window.__TAURI__.invoke(cmd, args);
    }
  }

  console.log(`[Mock Invoke] ${cmd}`, args);
  if (cmd === 'get_settings') {
    return JSON.parse(localStorage.getItem('tomappswitcher_settings')) || {
      rows: 4,
      columns: 4,
      cellWidth: 156,
      cellHeight: 48,
      modifier: 'Alt',
      key: 'Space',
      hotkeyMode: 'standard',
      activationBehavior: 'tap_toggle',
      multiWindowBehavior: 'focus_recent',
      showUnpinnedRunning: true,
      framelessOverlay: true,
      autoHideOnBlur: true,
      positionMode: 'active_monitor_center',
      centerMouseOnStartup: false,
      enableDebugLogging: false,
      theme: 'dark',
      appList: []
    };
  }
  if (cmd === 'save_settings') {
    localStorage.setItem('tomappswitcher_settings', JSON.stringify(args.settings));
    return;
  }
  if (cmd === 'get_switcher_snapshot') {
    return { cells: [], unpinnedWindows: [], totalRunningWindows: 0 };
  }
  if (cmd === 'get_running_windows') return [];
  if (cmd === 'extract_icon') return FALLBACK_SVG_ICON;
  if (cmd === 'get_settings_path') return 'settings.json';
  if (cmd === 'get_platform_status') {
    return { os: 'browser-mock', session: 'mock', supportsWindowEnumeration: false, supportsWindowFocus: false, supportsAltTabHook: false, accessibilityGranted: true, notes: null };
  }
  return null;
}

const FALLBACK_SVG_ICON = 'data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCIgZmlsbD0iIzYzNjZmMSIgd2lkdGg9IjMyIiBoZWlnaHQ9IjMyIj48cmVjdCB4PSIzIiB5PSI0IiB3aWR0aD0iMTgiIGhlaWdodD0iMTYiIHJ4PSIzIiBmaWxsPSIjNjM2NmYxIi8+PHJlY3QgeD0iNSIgeT0iOCIgd2lkdGg9IjE0IiBoZWlnaHQ9IjEwIiByeD0iMS41IiBmaWxsPSIjZTBlN2ZmIi8+PC9zdmc+';

const state = {
  settings: {
    rows: 4,
    columns: 4,
    cellWidth: 156,
    cellHeight: 48,
    modifier: 'Alt',
    key: 'Space',
    hotkeyMode: 'standard',
    activationBehavior: 'tap_toggle',
    multiWindowBehavior: 'focus_recent',
    showUnpinnedRunning: true,
    framelessOverlay: true,
    autoHideOnBlur: true,
    positionMode: 'active_monitor_center',
    centerMouseOnStartup: false,
    enableDebugLogging: false,
    theme: 'dark',
    cellColor: undefined,
    highlightColor: undefined,
    appList: []
  },
  mode: 'switch', // 'switch' | 'edit'
  snapshot: {
    cells: [],
    unpinnedWindows: [],
    totalRunningWindows: 0
  },
  kbSelection: null, // { zone: 'grid', row, col } | { zone: 'unpinned', index }
  editingCell: null,
  contextTarget: null, // { row, col, cellState }
  pickerWindows: [],
  runningPickerCache: [],
  isRecordingHotkey: false,
  recordedHotkey: { modifier: 'Alt', key: 'Space' }
};

let elements = {};
let dragSession = null;
let wasJustDragging = false;
let lastSettingsModalTheme = 'dark';
let toastTimer = null;
let editPathDebounceTimer = null;
const iconCache = new Map();

function initElements() {
  elements = {
    hiddenFileInput: document.getElementById('hidden-file-input'),
    hiddenIconInput: document.getElementById('hidden-icon-input'),

    hotkeyPill: document.getElementById('hotkey-pill'),
    btnModeSwitch: document.getElementById('btn-mode-switch'),
    btnModeEdit: document.getElementById('btn-mode-edit'),
    btnRefresh: document.getElementById('btn-refresh'),
    btnSettings: document.getElementById('btn-settings'),
    btnHide: document.getElementById('btn-hide'),

    grid: document.getElementById('switcher-grid'),
    unpinnedBar: document.getElementById('unpinned-bar'),
    unpinnedList: document.getElementById('unpinned-list'),
    statusHint: document.getElementById('status-hint'),
    toast: document.getElementById('toast'),

    // Context Menu
    contextMenu: document.getElementById('context-menu'),
    ctxSwitch: document.getElementById('ctx-switch'),
    ctxPickWindow: document.getElementById('ctx-pick-window'),
    ctxNewInstance: document.getElementById('ctx-new-instance'),
    ctxCloseWindow: document.getElementById('ctx-close-window'),
    ctxEditCell: document.getElementById('ctx-edit-cell'),

    // Multi-Window Picker
    modalPicker: document.getElementById('modal-picker'),
    pickerTitle: document.getElementById('picker-title'),
    pickerList: document.getElementById('picker-list'),
    btnClosePicker: document.getElementById('btn-close-picker'),

    // Edit Modal
    modalEdit: document.getElementById('modal-edit'),
    editModalTitle: document.getElementById('edit-modal-title'),
    btnToggleRunningPicker: document.getElementById('btn-toggle-running-picker'),
    runningPickerPanel: document.getElementById('running-picker-panel'),
    runningPickerFilter: document.getElementById('running-picker-filter'),
    runningPickerList: document.getElementById('running-picker-list'),
    editName: document.getElementById('edit-name'),
    editQuickKey: document.getElementById('edit-quick-key'),
    editPath: document.getElementById('edit-path'),
    editArgs: document.getElementById('edit-args'),
    editIcon: document.getElementById('edit-icon'),
    editMatchExe: document.getElementById('edit-match-exe'),
    editMatchAppId: document.getElementById('edit-match-appid'),
    editMatchTitle: document.getElementById('edit-match-title'),
    editIconPreview: document.getElementById('edit-icon-preview'),
    noIconText: document.getElementById('no-icon-text'),
    btnBrowseFile: document.getElementById('btn-browse-file'),
    btnBrowseIcon: document.getElementById('btn-browse-icon'),
    btnSaveEdit: document.getElementById('btn-save-edit'),
    btnDeleteApp: document.getElementById('btn-delete-app'),
    btnCancelEdit: document.getElementById('btn-cancel-edit'),
    btnCloseEdit: document.getElementById('btn-close-edit'),

    // Settings Modal
    modalSettings: document.getElementById('modal-settings'),
    settingRows: document.getElementById('setting-rows'),
    settingCols: document.getElementById('setting-cols'),
    settingWidth: document.getElementById('setting-width'),
    settingHeight: document.getElementById('setting-height'),
    settingHotkey: document.getElementById('setting-hotkey'),
    btnRecordHotkey: document.getElementById('btn-record-hotkey'),
    hotkeyRecorderHint: document.getElementById('hotkey-recorder-hint'),
    settingMultiWindow: document.getElementById('setting-multi-window'),
    settingPositionMode: document.getElementById('setting-position-mode'),
    settingShowUnpinned: document.getElementById('setting-show-unpinned'),
    settingFrameless: document.getElementById('setting-frameless'),
    settingAutoHide: document.getElementById('setting-auto-hide'),
    settingCenterMouse: document.getElementById('setting-center-mouse'),
    settingDebugLogging: document.getElementById('setting-debug-logging'),
    settingTheme: document.getElementById('setting-theme'),
    settingCellColor: document.getElementById('setting-cell-color'),
    settingCellColorText: document.getElementById('setting-cell-color-text'),
    btnResetCellColor: document.getElementById('btn-reset-cell-color'),
    settingHighlightColor: document.getElementById('setting-highlight-color'),
    settingHighlightColorText: document.getElementById('setting-highlight-color-text'),
    btnResetHighlightColor: document.getElementById('btn-reset-highlight-color'),
    platformStatusBox: document.getElementById('platform-status-box'),
    settingFilepath: document.getElementById('setting-filepath'),
    btnOpenSettingsFolder: document.getElementById('btn-open-settings-folder'),
    btnSaveSettings: document.getElementById('btn-save-settings'),
    btnCancelSettings: document.getElementById('btn-cancel-settings'),
    btnCloseSettings: document.getElementById('btn-close-settings'),
    btnExitApp: document.getElementById('btn-exit-app')
  };
}

function showToast(message, type = 'info') {
  if (!elements.toast) return;
  elements.toast.textContent = message;
  elements.toast.classList.toggle('toast-error', type === 'error');
  elements.toast.classList.remove('hidden');
  clearTimeout(toastTimer);
  const duration = type === 'error' ? 4500 : 2400;
  toastTimer = setTimeout(() => {
    elements.toast.classList.add('hidden');
  }, duration);
}

function isAnyModalOpen() {
  const editOpen = elements.modalEdit && !elements.modalEdit.classList.contains('hidden');
  const settingsOpen = elements.modalSettings && !elements.modalSettings.classList.contains('hidden');
  const pickerOpen = elements.modalPicker && !elements.modalPicker.classList.contains('hidden');
  return editOpen || settingsOpen || pickerOpen;
}

function syncUiStateToBackend() {
  invoke('set_ui_state', {
    editMode: state.mode === 'edit',
    modalOpen: isAnyModalOpen()
  }).catch(() => {});
}

async function getCachedIcon(path) {
  if (!path) return null;
  if (iconCache.has(path)) return iconCache.get(path);
  try {
    const iconData = await invoke('extract_icon', { path });
    if (iconData) {
      iconCache.set(path, iconData);
      return iconData;
    }
  } catch (_) {}
  return null;
}

function applyThemeAndColors() {
  const theme = state.settings.theme || 'dark';
  document.documentElement.setAttribute('data-theme', theme);
  const defaults = H.getThemeDefaultColors(theme);
  const cellColor = H.normalizeHexColor(state.settings.cellColor, defaults.cellColor);
  const highlightColor = H.normalizeHexColor(state.settings.highlightColor, defaults.highlightColor);
  document.documentElement.style.setProperty('--cell-color', cellColor);
  document.documentElement.style.setProperty('--highlight-color', highlightColor);
}

function updateHotkeyPill() {
  if (!elements.hotkeyPill) return;
  const label = state.settings.modifier
    ? `${state.settings.modifier}+${state.settings.key}`
    : state.settings.key;
  elements.hotkeyPill.textContent = label || 'No Hotkey';
}

function updateFooterHint() {
  if (!elements.statusHint) return;
  if (state.mode === 'edit') {
    elements.statusHint.innerHTML =
      'Click cell to edit &middot; Drag cells or running apps onto grid &middot; Drop files from Explorer/Finder';
  } else {
    elements.statusHint.innerHTML =
      '<span class="hint-key">Click</span> / <span class="hint-key">Quick Key</span> / <span class="hint-key">Arrows+Enter</span> switch or launch &middot; <span class="hint-key">Shift+Click</span> new instance &middot; <span class="hint-key">Esc</span> hide';
  }
}

function getCellMatchState(row, col) {
  if (!state.snapshot || !state.snapshot.cells) return null;
  return state.snapshot.cells.find(c => Number(c.row) === Number(row) && Number(c.col) === Number(col)) || null;
}

function hasVisibleUnpinnedBar() {
  return Boolean(
    state.settings.showUnpinnedRunning &&
    state.snapshot &&
    state.snapshot.unpinnedWindows &&
    state.snapshot.unpinnedWindows.length > 0
  );
}

function fitWindowToGrid() {
  const { rows, columns, cellWidth, cellHeight } = state.settings;
  invoke('resize_window_to_grid', {
    rows: Number(rows),
    columns: Number(columns),
    cellWidth: Number(cellWidth),
    cellHeight: Number(cellHeight),
    showUnpinnedBar: hasVisibleUnpinnedBar()
  }).catch(() => {});
}

async function loadSettings() {
  try {
    const loaded = await invoke('get_settings');
    if (loaded && loaded.rows) {
      state.settings = loaded;
      if (!Array.isArray(state.settings.appList)) {
        state.settings.appList = loaded.shortcutList || [];
      }
    }
    applyThemeAndColors();
    updateHotkeyPill();
  } catch (err) {
    console.error('Failed to load settings:', err);
  }
}

async function saveSettings() {
  try {
    const res = await invoke('save_settings', { settings: state.settings });
    if (res && res.hotkeyRegistered === false) {
      // Backend kept the previous working shortcut; sync local state & notify user
      if (res.activeKey) {
        state.settings.modifier = res.activeModifier || '';
        state.settings.key = res.activeKey;
      }
      updateHotkeyPill();
      showToast(res.hotkeyError || 'Could not register global hotkey (OS conflict).', 'error');
      return res;
    }
    updateHotkeyPill();
    return res;
  } catch (err) {
    console.error('Failed to save settings:', err);
    showToast(`Failed to save settings: ${err}`, 'error');
    return null;
  }
}

async function refreshSnapshot() {
  try {
    const snap = await invoke('get_switcher_snapshot');
    if (snap) {
      state.snapshot = snap;
      renderAll();
      fitWindowToGrid();
    }
  } catch (err) {
    console.error('Failed to refresh snapshot:', err);
  }
}

function renderAll() {
  renderGrid();
  renderUnpinnedBar();
  updateFooterHint();
}

function renderGrid() {
  const { rows, columns, cellWidth, cellHeight } = state.settings;
  elements.grid.style.gridTemplateRows = `repeat(${rows}, ${cellHeight}px)`;
  elements.grid.style.gridTemplateColumns = `repeat(${columns}, ${cellWidth}px)`;
  elements.grid.innerHTML = '';

  for (let r = 1; r <= rows; r++) {
    for (let c = 1; c <= columns; c++) {
      const app = H.findAppAt(state.settings.appList, r, c);
      const matchState = getCellMatchState(r, c);
      elements.grid.appendChild(createCellElement(r, c, app, matchState));
    }
  }

  document.body.classList.toggle('edit-mode', state.mode === 'edit');
}

function createCellElement(row, col, app, matchState) {
  const cell = document.createElement('div');
  const target = H.getAppTarget(app);
  const isPopulated = Boolean(app && target.trim() !== '');
  const isRunning = Boolean(matchState && matchState.isRunning);
  const isFocused = Boolean(matchState && matchState.isFocused);
  const winCount = matchState ? matchState.windowCount : 0;

  let classes = ['cell-app'];
  if (!isPopulated) {
    classes.push('empty');
  } else if (isRunning) {
    classes.push('is-running');
    if (isFocused) classes.push('is-focused');
  } else {
    classes.push('not-running');
  }

  if (
    state.mode === 'switch' &&
    state.kbSelection &&
    state.kbSelection.zone === 'grid' &&
    state.kbSelection.row === row &&
    state.kbSelection.col === col
  ) {
    classes.push('kb-selected');
  }

  cell.className = classes.join(' ');
  cell.style.width = `${state.settings.cellWidth}px`;
  cell.style.height = `${state.settings.cellHeight}px`;
  cell.dataset.row = row;
  cell.dataset.col = col;

  if (isPopulated) {
    const iconWrap = document.createElement('div');
    iconWrap.className = 'cell-icon-wrap';

    const img = document.createElement('img');
    img.className = 'cell-icon';
    img.src = FALLBACK_SVG_ICON;

    const customImg = H.getAppImage(app);
    const iconSource = customImg && customImg.trim() !== '' ? customImg : target;
    getCachedIcon(iconSource)
      .then(data => { if (data) img.src = data; })
      .catch(() => {});

    iconWrap.appendChild(img);

    if (isRunning) {
      const dot = document.createElement('span');
      dot.className = 'running-dot';
      dot.title = `${winCount} window${winCount === 1 ? '' : 's'} open`;
      iconWrap.appendChild(dot);
    }

    const nameEl = document.createElement('span');
    nameEl.className = 'cell-name';
    nameEl.textContent = H.getAppName(app) || 'App';
    cell.title = isRunning
      ? `${H.getAppName(app)} (Running: ${winCount} window${winCount === 1 ? '' : 's'})`
      : `${H.getAppName(app)} (Click to launch)`;

    cell.appendChild(iconWrap);
    cell.appendChild(nameEl);

    const quickKey = H.getAppQuickKey(app);
    if (winCount > 1 || quickKey) {
      const badges = document.createElement('div');
      badges.className = 'cell-badges';
      if (winCount > 1) {
        const countBadge = document.createElement('span');
        countBadge.className = 'win-count-badge';
        countBadge.textContent = String(winCount);
        badges.appendChild(countBadge);
      }
      if (quickKey) {
        const keyBadge = document.createElement('span');
        keyBadge.className = 'quick-key-badge';
        keyBadge.textContent = quickKey;
        badges.appendChild(keyBadge);
      }
      cell.appendChild(badges);
    }
  } else {
    const label = document.createElement('span');
    label.className = 'cell-empty-label';
    label.textContent = state.mode === 'edit' ? `+ (${row},${col})` : '';
    cell.appendChild(label);

    if (state.mode === 'edit') {
      const defKey = H.getAvailableDefaultQuickKey(state.settings.appList, row, col);
      if (defKey) {
        const keyBadge = document.createElement('span');
        keyBadge.className = 'quick-key-badge';
        keyBadge.style.opacity = '0.55';
        keyBadge.textContent = defKey;
        cell.appendChild(keyBadge);
      }
    }
  }

  cell.addEventListener('click', (e) => {
    closeContextMenu();
    if (wasJustDragging) {
      wasJustDragging = false;
      return;
    }
    handleCellClick(e, row, col);
  });

  cell.addEventListener('contextmenu', (e) => {
    e.preventDefault();
    e.stopPropagation();
    if (state.mode === 'edit') {
      openEditModal(row, col, H.findAppAt(state.settings.appList, row, col));
    } else if (isPopulated) {
      openContextMenu(e.clientX, e.clientY, row, col, matchState);
    }
  });

  setupCellPointerEvents(cell, row, col, app);
  cell.addEventListener('dragover', (e) => e.preventDefault());
  cell.addEventListener('drop', (e) => handleExternalFileDrop(e, row, col));

  return cell;
}

function renderUnpinnedBar() {
  if (!hasVisibleUnpinnedBar()) {
    elements.unpinnedBar.classList.add('hidden');
    elements.unpinnedList.innerHTML = '';
    return;
  }

  elements.unpinnedBar.classList.remove('hidden');
  elements.unpinnedList.innerHTML = '';

  state.snapshot.unpinnedWindows.forEach((win, idx) => {
    const pill = document.createElement('div');
    const isKbSel =
      state.mode === 'switch' &&
      state.kbSelection &&
      state.kbSelection.zone === 'unpinned' &&
      state.kbSelection.index === idx;

    pill.className = `unpinned-pill${win.isFocused ? ' is-focused' : ''}${isKbSel ? ' kb-selected' : ''}`;
    pill.title = `${win.appName} — ${win.title}`;

    const img = document.createElement('img');
    img.src = FALLBACK_SVG_ICON;
    if (win.executablePath) {
      getCachedIcon(win.executablePath)
        .then(data => { if (data) img.src = data; })
        .catch(() => {});
    }

    const textWrap = document.createElement('div');
    textWrap.className = 'unpinned-pill-text';

    const nameEl = document.createElement('span');
    nameEl.className = 'unpinned-pill-name';
    nameEl.textContent = win.appName || win.title;

    const titleEl = document.createElement('span');
    titleEl.className = 'unpinned-pill-title';
    titleEl.textContent = win.title;

    textWrap.appendChild(nameEl);
    textWrap.appendChild(titleEl);

    const pinBtn = document.createElement('button');
    pinBtn.type = 'button';
    pinBtn.className = 'unpinned-pin-btn';
    pinBtn.title = 'Pin to next empty grid cell';
    pinBtn.textContent = '+';
    pinBtn.addEventListener('click', async (e) => {
      e.stopPropagation();
      await pinRunningWindowToGrid(win);
    });

    pill.appendChild(img);
    pill.appendChild(textWrap);
    pill.appendChild(pinBtn);

    pill.addEventListener('click', async () => {
      if (wasJustDragging) {
        wasJustDragging = false;
        return;
      }
      if (state.mode === 'edit') return;
      try {
        await invoke('focus_window', { windowId: win.windowId });
      } catch (err) {
        showToast(`Failed to switch: ${err}`);
      }
    });

    setupUnpinnedPillPointerEvents(pill, win, img);

    elements.unpinnedList.appendChild(pill);
    if (isKbSel) {
      pill.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    }
  });
}

async function pinRunningWindowToGrid(win) {
  const slot = H.findFirstEmptyCell(state.settings.appList, state.settings.rows, state.settings.columns);
  if (!slot) {
    showToast('Grid is full! Increase Rows/Cols in Settings or clear a cell.');
    return;
  }

  H.pinRunningWindowToCell(state.settings.appList, win, slot.row, slot.col);
  await saveSettings();
  await refreshSnapshot();
  showToast(`Pinned ${win.appName} to (${slot.row}, ${slot.col})`);
}

function setupUnpinnedPillPointerEvents(pill, win, imgEl) {
  pill.addEventListener('pointerdown', (e) => {
    if (state.mode !== 'edit' || e.button !== 0) return;
    if (e.target && e.target.closest('.unpinned-pin-btn')) return;

    dragSession = {
      kind: 'unpinned',
      win,
      iconSrc: imgEl ? imgEl.src : FALLBACK_SVG_ICON,
      startX: e.clientX,
      startY: e.clientY,
      isDragging: false,
      pointerId: e.pointerId
    };
    try { pill.setPointerCapture(e.pointerId); } catch (_) {}
  });

  pill.addEventListener('pointermove', (e) => {
    if (!dragSession || dragSession.kind !== 'unpinned' || dragSession.win !== win) return;
    const dx = Math.abs(e.clientX - dragSession.startX);
    const dy = Math.abs(e.clientY - dragSession.startY);

    if (!dragSession.isDragging && (dx > 5 || dy > 5)) {
      dragSession.isDragging = true;
      document.body.classList.add('is-dragging');
      pill.classList.add('drag-source');
      createDragGhost(win.appName || win.title || 'App', dragSession.iconSrc, e.clientX, e.clientY);
    }

    if (dragSession.isDragging) {
      updateDragGhost(e.clientX, e.clientY);
      updateDragOverTarget(e.clientX, e.clientY);
    }
  });

  pill.addEventListener('pointerup', async (e) => {
    if (!dragSession || dragSession.kind !== 'unpinned' || dragSession.win !== win) return;
    try { pill.releasePointerCapture(dragSession.pointerId); } catch (_) {}

    const wasDragging = dragSession.isDragging;
    cleanupDragGhost();
    document.body.classList.remove('is-dragging');
    pill.classList.remove('drag-source');
    clearAllDragOver();
    dragSession = null;

    if (wasDragging) {
      wasJustDragging = true;
      const targetEl = getCellFromPoint(e.clientX, e.clientY);
      if (targetEl) {
        const dstRow = Number(targetEl.dataset.row);
        const dstCol = Number(targetEl.dataset.col);
        if (dstRow > 0 && dstCol > 0) {
          H.pinRunningWindowToCell(state.settings.appList, win, dstRow, dstCol);
          await saveSettings();
          await refreshSnapshot();
          showToast(`Pinned ${win.appName} to (${dstRow}, ${dstCol})`);
        }
      }
    }
  });

  pill.addEventListener('pointercancel', () => {
    if (!dragSession || dragSession.kind !== 'unpinned' || dragSession.win !== win) return;
    cleanupDragGhost();
    document.body.classList.remove('is-dragging');
    pill.classList.remove('drag-source');
    clearAllDragOver();
    dragSession = null;
  });
}

async function handleCellClick(e, row, col) {
  const app = H.findAppAt(state.settings.appList, row, col);
  if (state.mode === 'edit') {
    openEditModal(row, col, app);
    return;
  }
  if (!app || !H.getAppTarget(app).trim()) return;

  const forceLaunch = Boolean(e && e.shiftKey);
  await activateGridCell(row, col, forceLaunch);
}

async function activateGridCell(row, col, forceLaunch = false) {
  try {
    const res = await invoke('switch_or_launch', {
      row: Number(row),
      col: Number(col),
      forceLaunch
    });
    if (res && res.action === 'pick_window' && Array.isArray(res.windows)) {
      const app = H.findAppAt(state.settings.appList, row, col);
      openWindowPicker(H.getAppName(app) || 'App', res.windows);
    }
  } catch (err) {
    console.error('[switch_or_launch] Error:', err);
    showToast(`Action failed: ${err}`);
  }
}

// --- Context Menu ---

function openContextMenu(x, y, row, col, cellState) {
  state.contextTarget = { row, col, cellState };
  const isRunning = Boolean(cellState && cellState.isRunning);
  const winCount = cellState ? cellState.windowCount : 0;

  elements.ctxSwitch.textContent = isRunning ? 'Switch to App' : 'Launch App';
  elements.ctxPickWindow.classList.toggle('hidden', winCount <= 1);
  if (winCount > 1) {
    elements.ctxPickWindow.textContent = `Choose Window (${winCount})...`;
  }
  elements.ctxCloseWindow.classList.toggle('hidden', !isRunning);

  elements.contextMenu.classList.remove('hidden');
  const maxX = window.innerWidth - elements.contextMenu.offsetWidth - 8;
  const maxY = window.innerHeight - elements.contextMenu.offsetHeight - 8;
  elements.contextMenu.style.left = `${Math.max(4, Math.min(x, maxX))}px`;
  elements.contextMenu.style.top = `${Math.max(4, Math.min(y, maxY))}px`;
}

function closeContextMenu() {
  if (elements.contextMenu) {
    elements.contextMenu.classList.add('hidden');
  }
  state.contextTarget = null;
}

// --- Multi-Window Picker Modal ---

function openWindowPicker(appName, windows) {
  state.pickerWindows = windows || [];
  elements.pickerTitle.textContent = `${appName} (${state.pickerWindows.length} windows)`;
  elements.pickerList.innerHTML = '';

  state.pickerWindows.forEach((win, idx) => {
    const rowEl = document.createElement('div');
    rowEl.className = 'picker-item';

    if (idx < 9) {
      const keyCap = document.createElement('span');
      keyCap.className = 'quick-key-badge';
      keyCap.textContent = String(idx + 1);
      rowEl.appendChild(keyCap);
    }

    const titleEl = document.createElement('span');
    titleEl.className = 'picker-item-title';
    titleEl.textContent = win.title || win.appName;
    rowEl.appendChild(titleEl);

    const closeBtn = document.createElement('button');
    closeBtn.type = 'button';
    closeBtn.className = 'icon-btn';
    closeBtn.title = 'Close this window';
    closeBtn.textContent = '×';
    closeBtn.addEventListener('click', async (e) => {
      e.stopPropagation();
      await invoke('close_running_window', { windowId: win.windowId }).catch(() => {});
      closeWindowPicker();
      setTimeout(refreshSnapshot, 200);
    });
    rowEl.appendChild(closeBtn);

    rowEl.addEventListener('click', async () => {
      closeWindowPicker();
      await invoke('focus_window', { windowId: win.windowId }).catch(err => showToast(`${err}`));
    });

    elements.pickerList.appendChild(rowEl);
  });

  elements.modalPicker.classList.remove('hidden');
  syncUiStateToBackend();
}

function closeWindowPicker() {
  elements.modalPicker.classList.add('hidden');
  state.pickerWindows = [];
  syncUiStateToBackend();
}

// --- Edit Mode Pointer Drag & Drop ---

function setupCellPointerEvents(cell, row, col, app) {
  cell.addEventListener('pointerdown', (e) => {
    if (state.mode !== 'edit' || e.button !== 0) return;
    if (!app || !H.getAppTarget(app)) return;

    dragSession = {
      kind: 'cell',
      srcRow: Number(row),
      srcCol: Number(col),
      startX: e.clientX,
      startY: e.clientY,
      isDragging: false,
      app,
      pointerId: e.pointerId
    };
    try { cell.setPointerCapture(e.pointerId); } catch (_) {}
  });

  cell.addEventListener('pointermove', (e) => {
    if (!dragSession || dragSession.kind !== 'cell' || dragSession.srcRow !== Number(row) || dragSession.srcCol !== Number(col)) return;
    const dx = Math.abs(e.clientX - dragSession.startX);
    const dy = Math.abs(e.clientY - dragSession.startY);

    if (!dragSession.isDragging && (dx > 5 || dy > 5)) {
      dragSession.isDragging = true;
      document.body.classList.add('is-dragging');
      cell.classList.add('drag-source');
      const imgInCell = cell.querySelector('.cell-icon');
      createDragGhost(H.getAppName(dragSession.app) || 'App', imgInCell ? imgInCell.src : null, e.clientX, e.clientY);
    }

    if (dragSession.isDragging) {
      updateDragGhost(e.clientX, e.clientY);
      updateDragOverTarget(e.clientX, e.clientY);
    }
  });

  cell.addEventListener('pointerup', async (e) => {
    if (!dragSession || dragSession.kind !== 'cell' || dragSession.srcRow !== Number(row) || dragSession.srcCol !== Number(col)) return;
    try { cell.releasePointerCapture(dragSession.pointerId); } catch (_) {}

    const wasDragging = dragSession.isDragging;
    const srcRow = dragSession.srcRow;
    const srcCol = dragSession.srcCol;

    cleanupDragGhost();
    document.body.classList.remove('is-dragging');
    cell.classList.remove('drag-source');
    clearAllDragOver();

    if (wasDragging) {
      wasJustDragging = true;
      const targetEl = getCellFromPoint(e.clientX, e.clientY);
      if (targetEl) {
        const dstRow = Number(targetEl.dataset.row);
        const dstCol = Number(targetEl.dataset.col);
        if (dstRow > 0 && dstCol > 0 && !(dstRow === srcRow && dstCol === srcCol)) {
          H.moveOrSwapApps(state.settings.appList, srcRow, srcCol, dstRow, dstCol);
          await saveSettings();
          await refreshSnapshot();
        }
      }
    }
    dragSession = null;
  });

  cell.addEventListener('pointercancel', () => {
    if (!dragSession || dragSession.kind !== 'cell' || dragSession.srcRow !== Number(row) || dragSession.srcCol !== Number(col)) return;
    cleanupDragGhost();
    document.body.classList.remove('is-dragging');
    cell.classList.remove('drag-source');
    clearAllDragOver();
    dragSession = null;
  });
}

function createDragGhost(label, iconSrc, x, y) {
  cleanupDragGhost();
  const ghost = document.createElement('div');
  ghost.id = 'drag-ghost-preview';
  ghost.style.width = `${state.settings.cellWidth}px`;
  ghost.style.height = `${state.settings.cellHeight}px`;

  if (iconSrc) {
    const img = document.createElement('img');
    img.src = iconSrc;
    ghost.appendChild(img);
  }

  const name = document.createElement('span');
  name.className = 'cell-name';
  name.textContent = label || 'App';
  ghost.appendChild(name);
  document.body.appendChild(ghost);
  updateDragGhost(x, y);
}

function updateDragGhost(x, y) {
  const ghost = document.getElementById('drag-ghost-preview');
  if (ghost) {
    ghost.style.left = `${x}px`;
    ghost.style.top = `${y}px`;
  }
}

function cleanupDragGhost() {
  const ghost = document.getElementById('drag-ghost-preview');
  if (ghost) ghost.remove();
}

function getCellFromPoint(x, y) {
  const el = document.elementFromPoint(x, y);
  return el ? el.closest('.cell-app') : null;
}

function updateDragOverTarget(x, y) {
  clearAllDragOver();
  const el = getCellFromPoint(x, y);
  if (el) el.classList.add('drag-over');
}

function clearAllDragOver() {
  document.querySelectorAll('.cell-app.drag-over').forEach(el => el.classList.remove('drag-over'));
}

// --- OS File Drop ---

async function addOrUpdateAppCell(dstRow, dstCol, rawName, filePath) {
  let cleanInput = filePath.trim().replace(/^file:\/\/\/?/, '');
  try { cleanInput = decodeURIComponent(cleanInput); } catch (_) {}

  let targetPath = cleanInput;
  let targetArgs = '';
  let targetName = rawName || '';
  let targetIcon = '';
  let exeName = '';
  let appId = '';

  try {
    const resolved = await invoke('resolve_item', { path: cleanInput });
    if (resolved && resolved.targetPath) {
      targetPath = resolved.targetPath;
      if (resolved.arguments) targetArgs = resolved.arguments;
      if (!targetName && resolved.name) targetName = resolved.name;
      if (resolved.iconPath) targetIcon = resolved.iconPath;
      if (resolved.executableName) exeName = resolved.executableName;
      if (resolved.appId) appId = resolved.appId;
    }
  } catch (_) {}

  if (!targetName) {
    targetName = H.extractFileNameFromPath(targetPath) || 'App';
  }

  let existing = H.findAppAt(state.settings.appList, dstRow, dstCol);
  if (!existing) {
    const defaultKey = H.getAvailableDefaultQuickKey(state.settings.appList, dstRow, dstCol);
    existing = {
      row: Number(dstRow),
      col: Number(dstCol),
      name: targetName,
      launchTarget: targetPath,
      arguments: targetArgs,
      imageLocation: targetIcon,
      quickKey: defaultKey || null,
      matchRule: {
        executableName: exeName || null,
        appId: appId || null,
        titlePattern: null
      }
    };
    state.settings.appList.push(existing);
  } else {
    existing.name = targetName;
    existing.launchTarget = targetPath;
    existing.arguments = targetArgs;
    if (targetIcon) existing.imageLocation = targetIcon;
    existing.matchRule = {
      executableName: exeName || null,
      appId: appId || null,
      titlePattern: existing.matchRule ? existing.matchRule.titlePattern : null
    };
  }

  await saveSettings();
  await refreshSnapshot();
}

async function handleExternalFileDrop(e, dstRow, dstCol) {
  e.preventDefault();
  e.stopPropagation();
  if (state.mode !== 'edit') return;

  let filePath = '';
  let name = '';
  if (e.dataTransfer && e.dataTransfer.files && e.dataTransfer.files.length > 0) {
    const f = e.dataTransfer.files[0];
    filePath = f.path || f.name;
    name = f.name ? f.name.replace(/\.[^/.]+$/, '') : '';
  } else if (e.dataTransfer) {
    filePath = (e.dataTransfer.getData('text/plain') || e.dataTransfer.getData('text/uri-list') || '').trim();
  }
  if (filePath) {
    await addOrUpdateAppCell(dstRow, dstCol, name, filePath);
  }
}

function setupTauriListeners() {
  if (!(window.__TAURI__ && window.__TAURI__.event && typeof window.__TAURI__.event.listen === 'function')) {
    return;
  }

  // Receive fresh running-window snapshot immediately on global hotkey activation
  window.__TAURI__.event.listen('switcher://activated', (event) => {
    closeContextMenu();
    closeWindowPicker();
    if (event.payload) {
      state.snapshot = event.payload;
    }
    state.kbSelection = null;
    renderAll();
  }).catch(() => {});

  // Native file drag-and-drop with DPI scaling adjustment
  window.__TAURI__.event.listen('tauri://drag-drop', async (event) => {
    if (state.mode !== 'edit') return;
    const paths = event.payload && event.payload.paths ? event.payload.paths : [];
    const pos = event.payload && event.payload.position ? event.payload.position : null;
    if (paths.length > 0 && pos) {
      const logicalPos = H.convertPhysicalToLogicalPosition(pos, window.devicePixelRatio || 1);
      const targetEl = logicalPos ? document.elementFromPoint(logicalPos.x, logicalPos.y) : null;
      const cellEl = targetEl ? targetEl.closest('.cell-app') : null;
      if (cellEl) {
        const dstRow = Number(cellEl.dataset.row);
        const dstCol = Number(cellEl.dataset.col);
        const filePath = paths[0];
        const name = filePath.split(/[\\/]/).pop().replace(/\.[^/.]+$/, '');
        await addOrUpdateAppCell(dstRow, dstCol, name, filePath);
      }
    }
  }).catch(() => {});
}

// --- Edit Modal & "Pick Running App" ---

function openEditModal(row, col, app) {
  state.editingCell = { row: Number(row), col: Number(col) };
  elements.editModalTitle.textContent = `Edit Cell (Row ${row}, Col ${col})`;
  elements.editName.value = H.getAppName(app);
  elements.editQuickKey.value = app
    ? H.getAppQuickKey(app)
    : H.getAvailableDefaultQuickKey(state.settings.appList, row, col);
  elements.editPath.value = H.getAppTarget(app);
  elements.editArgs.value = H.getAppArguments(app);
  elements.editIcon.value = H.getAppImage(app);

  const rule = H.getAppMatchRule(app);
  elements.editMatchExe.value = rule.executableName;
  elements.editMatchAppId.value = rule.appId;
  elements.editMatchTitle.value = rule.titlePattern;

  elements.runningPickerPanel.classList.add('hidden');
  elements.runningPickerFilter.value = '';

  updateIconPreview();
  elements.modalEdit.classList.remove('hidden');
  syncUiStateToBackend();

  setTimeout(() => {
    elements.editName.focus();
    elements.editName.select();
  }, 0);
}

function closeEditModal() {
  elements.modalEdit.classList.add('hidden');
  state.editingCell = null;
  syncUiStateToBackend();
}

async function renderRunningAppPickerList() {
  const query = (elements.runningPickerFilter.value || '').trim().toLowerCase();
  elements.runningPickerList.innerHTML = '';

  const filtered = state.runningPickerCache.filter(w => {
    if (!query) return true;
    return (
      (w.appName || '').toLowerCase().includes(query) ||
      (w.title || '').toLowerCase().includes(query) ||
      (w.executablePath || '').toLowerCase().includes(query)
    );
  });

  if (filtered.length === 0) {
    const empty = document.createElement('div');
    empty.style.cssText = 'font-size:12px;color:var(--text-muted);padding:6px;';
    empty.textContent = 'No matching running windows found.';
    elements.runningPickerList.appendChild(empty);
    return;
  }

  for (const win of filtered) {
    const row = document.createElement('div');
    row.className = 'running-pick-row';

    const img = document.createElement('img');
    img.src = FALLBACK_SVG_ICON;
    if (win.executablePath) {
      getCachedIcon(win.executablePath).then(d => { if (d) img.src = d; }).catch(() => {});
    }

    const meta = document.createElement('div');
    meta.className = 'running-pick-meta';

    const appSpan = document.createElement('span');
    appSpan.className = 'running-pick-app';
    appSpan.textContent = win.appName || 'App';

    const winSpan = document.createElement('span');
    winSpan.className = 'running-pick-win';
    winSpan.textContent = win.title || win.executablePath || '';

    meta.appendChild(appSpan);
    meta.appendChild(winSpan);

    row.appendChild(img);
    row.appendChild(meta);

    row.addEventListener('click', () => {
      elements.editName.value = win.appName || H.extractFileNameFromPath(win.executablePath || '');
      if (win.executablePath) {
        elements.editPath.value = win.executablePath;
        elements.editMatchExe.value = win.executablePath.split(/[\\/]/).pop() || '';
      }
      if (win.appId) {
        elements.editMatchAppId.value = win.appId;
      }
      elements.runningPickerPanel.classList.add('hidden');
      updateIconPreview();
    });

    elements.runningPickerList.appendChild(row);
  }
}

async function updateIconPreview() {
  const path = elements.editPath.value.trim();
  const customIcon = elements.editIcon.value.trim();
  const source = customIcon || path;

  if (source) {
    const data = await getCachedIcon(source);
    if (data) {
      elements.editIconPreview.src = data;
      elements.editIconPreview.classList.remove('hidden');
      elements.noIconText.classList.add('hidden');
      return;
    }
  }
  elements.editIconPreview.classList.add('hidden');
  elements.noIconText.classList.remove('hidden');
}

// --- Settings Modal ---

function startHotkeyRecording() {
  if (state.isRecordingHotkey) return;
  state.isRecordingHotkey = true;
  elements.settingHotkey.classList.add('recording');
  elements.settingHotkey.value = 'Press keys…';
  if (elements.btnRecordHotkey) elements.btnRecordHotkey.textContent = 'Cancel';
  if (elements.hotkeyRecorderHint) {
    elements.hotkeyRecorderHint.textContent = 'Press key combo now (Esc to cancel)';
  }
  elements.settingHotkey.focus();
  invoke('suspend_hotkey').catch(() => {});
}

function stopHotkeyRecording(restoreCurrent = true) {
  if (!state.isRecordingHotkey) return;
  state.isRecordingHotkey = false;
  elements.settingHotkey.classList.remove('recording');
  if (restoreCurrent) {
    elements.settingHotkey.value = H.formatHotkeyDisplay(
      state.recordedHotkey.modifier,
      state.recordedHotkey.key
    );
  }
  if (elements.btnRecordHotkey) elements.btnRecordHotkey.textContent = 'Record';
  if (elements.hotkeyRecorderHint) {
    elements.hotkeyRecorderHint.textContent = 'Click field or Record, then press keys';
  }
  invoke('resume_hotkey').catch(() => {});
}

function openSettingsModal() {
  elements.settingRows.value = state.settings.rows;
  elements.settingCols.value = state.settings.columns;
  elements.settingWidth.value = state.settings.cellWidth;
  elements.settingHeight.value = state.settings.cellHeight;
  state.recordedHotkey = {
    modifier: state.settings.modifier || '',
    key: state.settings.key || 'Space'
  };
  elements.settingHotkey.value = H.formatHotkeyDisplay(
    state.recordedHotkey.modifier,
    state.recordedHotkey.key
  );
  elements.settingHotkey.classList.remove('recording');
  if (elements.btnRecordHotkey) elements.btnRecordHotkey.textContent = 'Record';
  if (elements.hotkeyRecorderHint) {
    elements.hotkeyRecorderHint.textContent = 'Click field or Record, then press keys';
  }
  elements.settingMultiWindow.value = state.settings.multiWindowBehavior || 'focus_recent';
  elements.settingPositionMode.value = state.settings.positionMode || 'active_monitor_center';
  elements.settingShowUnpinned.checked = Boolean(state.settings.showUnpinnedRunning);
  elements.settingFrameless.checked = Boolean(state.settings.framelessOverlay);
  elements.settingAutoHide.checked = Boolean(state.settings.autoHideOnBlur);
  elements.settingCenterMouse.checked = Boolean(state.settings.centerMouseOnStartup);
  elements.settingDebugLogging.checked = Boolean(state.settings.enableDebugLogging);

  const theme = state.settings.theme || 'dark';
  elements.settingTheme.value = theme;
  lastSettingsModalTheme = theme;

  const defaults = H.getThemeDefaultColors(theme);
  const cellColor = H.normalizeHexColor(state.settings.cellColor, defaults.cellColor);
  const highlightColor = H.normalizeHexColor(state.settings.highlightColor, defaults.highlightColor);
  elements.settingCellColor.value = cellColor;
  elements.settingCellColorText.value = cellColor;
  elements.settingHighlightColor.value = highlightColor;
  elements.settingHighlightColorText.value = highlightColor;

  invoke('get_settings_path')
    .then(p => { if (p) elements.settingFilepath.value = p; })
    .catch(() => {});

  invoke('get_platform_status')
    .then(st => {
      if (st) {
        let html = `<strong>Platform:</strong> ${st.os} (${st.session})`;
        if (st.notes) html += `<br>${st.notes}`;
        elements.platformStatusBox.innerHTML = html;
        elements.platformStatusBox.classList.remove('hidden');
      }
    })
    .catch(() => {});

  elements.modalSettings.classList.remove('hidden');
  syncUiStateToBackend();
}

function closeSettingsModal() {
  stopHotkeyRecording(true);
  elements.modalSettings.classList.add('hidden');
  syncUiStateToBackend();
}

// --- Event Wiring ---

function setupEventListeners() {
  // Mode switching
  elements.btnModeSwitch.addEventListener('click', () => {
    state.mode = 'switch';
    elements.btnModeSwitch.classList.add('active');
    elements.btnModeEdit.classList.remove('active');
    syncUiStateToBackend();
    renderAll();
  });

  elements.btnModeEdit.addEventListener('click', () => {
    state.mode = 'edit';
    state.kbSelection = null;
    elements.btnModeEdit.classList.add('active');
    elements.btnModeSwitch.classList.remove('active');
    syncUiStateToBackend();
    renderAll();
  });

  elements.btnRefresh.addEventListener('click', refreshSnapshot);
  elements.btnSettings.addEventListener('click', openSettingsModal);
  elements.btnHide.addEventListener('click', () => invoke('hide_window').catch(() => {}));

  // Context Menu actions
  document.addEventListener('click', (e) => {
    if (!elements.contextMenu.contains(e.target)) closeContextMenu();
  });

  elements.ctxSwitch.addEventListener('click', async () => {
    if (!state.contextTarget) return;
    const { row, col } = state.contextTarget;
    closeContextMenu();
    await activateGridCell(row, col, false);
  });

  elements.ctxPickWindow.addEventListener('click', () => {
    if (!state.contextTarget || !state.contextTarget.cellState) return;
    const { row, col, cellState } = state.contextTarget;
    const app = H.findAppAt(state.settings.appList, row, col);
    closeContextMenu();
    openWindowPicker(H.getAppName(app) || 'App', cellState.windows || []);
  });

  elements.ctxNewInstance.addEventListener('click', async () => {
    if (!state.contextTarget) return;
    const { row, col } = state.contextTarget;
    closeContextMenu();
    await activateGridCell(row, col, true);
  });

  elements.ctxCloseWindow.addEventListener('click', async () => {
    if (!state.contextTarget || !state.contextTarget.cellState) return;
    const wins = state.contextTarget.cellState.windows || [];
    closeContextMenu();
    if (wins.length > 0) {
      await invoke('close_running_window', { windowId: wins[0].windowId }).catch(() => {});
      setTimeout(refreshSnapshot, 220);
    }
  });

  elements.ctxEditCell.addEventListener('click', () => {
    if (!state.contextTarget) return;
    const { row, col } = state.contextTarget;
    closeContextMenu();
    openEditModal(row, col, H.findAppAt(state.settings.appList, row, col));
  });

  // Picker modal close
  elements.btnClosePicker.addEventListener('click', closeWindowPicker);
  elements.modalPicker.addEventListener('click', (e) => {
    if (e.target === elements.modalPicker) closeWindowPicker();
  });

  // Edit modal listeners
  elements.btnCancelEdit.addEventListener('click', closeEditModal);
  elements.btnCloseEdit.addEventListener('click', closeEditModal);
  elements.modalEdit.addEventListener('click', (e) => {
    if (e.target === elements.modalEdit) closeEditModal();
  });

  elements.btnToggleRunningPicker.addEventListener('click', async () => {
    const willShow = elements.runningPickerPanel.classList.contains('hidden');
    if (willShow) {
      elements.runningPickerPanel.classList.remove('hidden');
      try {
        state.runningPickerCache = (await invoke('get_running_windows')) || [];
      } catch (_) {
        state.runningPickerCache = [];
      }
      renderRunningAppPickerList();
      elements.runningPickerFilter.focus();
    } else {
      elements.runningPickerPanel.classList.add('hidden');
    }
  });

  elements.runningPickerFilter.addEventListener('input', renderRunningAppPickerList);

  elements.editPath.addEventListener('input', () => {
    if (elements.editPath.value.trim() && !elements.editName.value.trim()) {
      elements.editName.value = H.extractFileNameFromPath(elements.editPath.value);
    }
    clearTimeout(editPathDebounceTimer);
    editPathDebounceTimer = setTimeout(updateIconPreview, 200);
  });
  elements.editIcon.addEventListener('input', updateIconPreview);

  elements.btnBrowseFile.addEventListener('click', async () => {
    try {
      const selected = await invoke('pick_file');
      if (selected) {
        const resolved = await invoke('resolve_item', { path: selected }).catch(() => null);
        if (resolved && resolved.targetPath) {
          elements.editPath.value = resolved.targetPath;
          if (resolved.arguments) elements.editArgs.value = resolved.arguments;
          if (resolved.name && !elements.editName.value.trim()) elements.editName.value = resolved.name;
          if (resolved.executableName) elements.editMatchExe.value = resolved.executableName;
          if (resolved.appId) elements.editMatchAppId.value = resolved.appId;
        } else {
          elements.editPath.value = selected;
          if (!elements.editName.value.trim()) {
            elements.editName.value = H.extractFileNameFromPath(selected);
          }
        }
        updateIconPreview();
      }
    } catch (e) {
      console.warn('pick_file failed:', e);
    }
  });

  elements.btnBrowseIcon.addEventListener('click', async () => {
    try {
      const selected = await invoke('pick_image');
      if (selected) {
        elements.editIcon.value = selected;
        updateIconPreview();
      }
    } catch (e) {
      console.warn('pick_image failed:', e);
    }
  });

  elements.btnSaveEdit.addEventListener('click', async () => {
    if (!state.editingCell) return;
    const { row, col } = state.editingCell;
    const target = elements.editPath.value.trim();
    const args = elements.editArgs.value.trim();
    let name = elements.editName.value.trim();
    if (!name && target) name = H.extractFileNameFromPath(target);
    const icon = elements.editIcon.value.trim();
    const quickKey = H.getAppQuickKey({ quickKey: elements.editQuickKey.value });

    const matchRule = {
      executableName: elements.editMatchExe.value.trim() || null,
      appId: elements.editMatchAppId.value.trim() || null,
      titlePattern: elements.editMatchTitle.value.trim() || null
    };

    if (!target && !name && !matchRule.titlePattern) {
      state.settings.appList = state.settings.appList.filter(
        a => !(H.getAppRow(a) === row && H.getAppCol(a) === col)
      );
    } else {
      // Ensure quickKey uniqueness across cells if set
      if (quickKey) {
        for (const other of state.settings.appList) {
          if (!(H.getAppRow(other) === row && H.getAppCol(other) === col) && H.getAppQuickKey(other) === quickKey) {
            other.quickKey = null;
          }
        }
      }

      let existing = H.findAppAt(state.settings.appList, row, col);
      if (!existing) {
        existing = {
          row,
          col,
          name: name || 'App',
          launchTarget: target,
          arguments: args || null,
          imageLocation: icon || null,
          quickKey: quickKey || null,
          matchRule
        };
        state.settings.appList.push(existing);
      } else {
        existing.name = name || 'App';
        existing.launchTarget = target;
        existing.arguments = args || null;
        existing.imageLocation = icon || null;
        existing.quickKey = quickKey || null;
        existing.matchRule = matchRule;
      }
    }

    await saveSettings();
    closeEditModal();
    await refreshSnapshot();
  });

  elements.btnDeleteApp.addEventListener('click', async () => {
    if (!state.editingCell) return;
    const { row, col } = state.editingCell;
    state.settings.appList = state.settings.appList.filter(
      a => !(H.getAppRow(a) === row && H.getAppCol(a) === col)
    );
    await saveSettings();
    closeEditModal();
    await refreshSnapshot();
  });

  // Hotkey Recorder listeners
  elements.settingHotkey.addEventListener('click', () => {
    if (!state.isRecordingHotkey) startHotkeyRecording();
  });
  if (elements.btnRecordHotkey) {
    elements.btnRecordHotkey.addEventListener('click', () => {
      if (state.isRecordingHotkey) {
        stopHotkeyRecording(true);
      } else {
        startHotkeyRecording();
      }
    });
  }
  elements.settingHotkey.addEventListener('blur', (e) => {
    // Allow clicking the Record/Cancel button without double-toggling
    if (e.relatedTarget === elements.btnRecordHotkey) return;
    if (state.isRecordingHotkey) stopHotkeyRecording(true);
  });

  // Capture-phase key listener while recording a global hotkey (intercepts Tab, Alt+Space, Esc cleanly)
  document.addEventListener('keydown', (e) => {
    if (!state.isRecordingHotkey) return;
    e.preventDefault();
    e.stopPropagation();

    const parsed = H.formatRecordedHotkeyEvent(e);
    if (parsed.status === 'cancel') {
      stopHotkeyRecording(true);
      return;
    }
    if (parsed.status === 'modifiers') {
      elements.settingHotkey.value = parsed.preview;
      return;
    }
    if (parsed.status === 'invalid') {
      showToast(parsed.reason, 'error');
      return;
    }
    if (parsed.status === 'recorded') {
      state.recordedHotkey = { modifier: parsed.modifier, key: parsed.key };
      elements.settingHotkey.value = parsed.display;
      stopHotkeyRecording(false);
    }
  }, true);

  document.addEventListener('keyup', () => {
    if (!state.isRecordingHotkey) return;
    elements.settingHotkey.value = 'Press keys…';
  }, true);

  // Settings Modal listeners
  elements.btnCancelSettings.addEventListener('click', closeSettingsModal);
  elements.btnCloseSettings.addEventListener('click', closeSettingsModal);
  elements.modalSettings.addEventListener('click', (e) => {
    if (e.target === elements.modalSettings) closeSettingsModal();
  });

  elements.settingTheme.addEventListener('change', (e) => {
    const newTheme = e.target.value;
    const resolved = H.resolveThemeChangeColors(
      lastSettingsModalTheme,
      newTheme,
      elements.settingCellColorText.value,
      elements.settingHighlightColorText.value
    );
    lastSettingsModalTheme = newTheme;
    elements.settingCellColor.value = resolved.cellColor;
    elements.settingCellColorText.value = resolved.cellColor;
    elements.settingHighlightColor.value = resolved.highlightColor;
    elements.settingHighlightColorText.value = resolved.highlightColor;
  });

  elements.settingCellColor.addEventListener('input', (e) => {
    elements.settingCellColorText.value = e.target.value;
  });
  elements.settingCellColorText.addEventListener('input', (e) => {
    if (/^#?[0-9a-fA-F]{6}$/.test(e.target.value.trim())) {
      elements.settingCellColor.value = H.normalizeHexColor(e.target.value);
    }
  });
  elements.settingHighlightColor.addEventListener('input', (e) => {
    elements.settingHighlightColorText.value = e.target.value;
  });
  elements.settingHighlightColorText.addEventListener('input', (e) => {
    if (/^#?[0-9a-fA-F]{6}$/.test(e.target.value.trim())) {
      elements.settingHighlightColor.value = H.normalizeHexColor(e.target.value);
    }
  });

  elements.btnResetCellColor.addEventListener('click', () => {
    const def = H.getThemeDefaultColors(elements.settingTheme.value || 'dark').cellColor;
    elements.settingCellColor.value = def;
    elements.settingCellColorText.value = def;
  });

  elements.btnResetHighlightColor.addEventListener('click', () => {
    const def = H.getThemeDefaultColors(elements.settingTheme.value || 'dark').highlightColor;
    elements.settingHighlightColor.value = def;
    elements.settingHighlightColorText.value = def;
  });

  elements.btnOpenSettingsFolder.addEventListener('click', () => {
    invoke('open_settings_folder').catch(() => {});
  });

  elements.btnExitApp.addEventListener('click', () => {
    invoke('exit_app').catch(() => {});
  });

  elements.btnSaveSettings.addEventListener('click', async () => {
    stopHotkeyRecording(true);
    state.settings.rows = H.clampSettingsValue(elements.settingRows.value, 1, 20);
    state.settings.columns = H.clampSettingsValue(elements.settingCols.value, 1, 20);
    state.settings.cellWidth = H.clampSettingsValue(elements.settingWidth.value, 80, 400);
    state.settings.cellHeight = H.clampSettingsValue(elements.settingHeight.value, 32, 150);

    state.settings.modifier = state.recordedHotkey.modifier || '';
    state.settings.key = state.recordedHotkey.key || 'Space';

    state.settings.multiWindowBehavior = elements.settingMultiWindow.value || 'focus_recent';
    state.settings.positionMode = elements.settingPositionMode.value || 'active_monitor_center';
    state.settings.showUnpinnedRunning = elements.settingShowUnpinned.checked;
    state.settings.framelessOverlay = elements.settingFrameless.checked;
    state.settings.autoHideOnBlur = elements.settingAutoHide.checked;
    state.settings.centerMouseOnStartup = elements.settingCenterMouse.checked;
    state.settings.enableDebugLogging = elements.settingDebugLogging.checked;

    const theme = elements.settingTheme.value || 'dark';
    state.settings.theme = theme;
    const defaults = H.getThemeDefaultColors(theme);
    state.settings.cellColor = H.normalizeHexColor(elements.settingCellColorText.value, defaults.cellColor);
    state.settings.highlightColor = H.normalizeHexColor(elements.settingHighlightColorText.value, defaults.highlightColor);

    applyThemeAndColors();
    await saveSettings();
    closeSettingsModal();
    await refreshSnapshot();
  });

  // Global Keyboard Controller (Switch Mode Navigation, Quick Keys, Multi-Window Picker, Escape)
  document.addEventListener('keydown', async (e) => {
    const isPickerOpen = !elements.modalPicker.classList.contains('hidden');
    const isContextMenuOpen = !elements.contextMenu.classList.contains('hidden');
    const isEditModalOpen = !elements.modalEdit.classList.contains('hidden');
    const isSettingsModalOpen = !elements.modalSettings.classList.contains('hidden');

    if (e.key === 'Escape') {
      e.preventDefault();
      const action = H.handleEscapeAction({
        isPickerOpen,
        isContextMenuOpen,
        isEditModalOpen,
        isSettingsModalOpen
      });
      if (action === 'close_picker') closeWindowPicker();
      else if (action === 'close_context_menu') closeContextMenu();
      else if (action === 'close_edit_modal') closeEditModal();
      else if (action === 'close_settings_modal') closeSettingsModal();
      else invoke('hide_window').catch(() => {});
      return;
    }

    // Number keys 1-9 inside multi-window picker
    if (isPickerOpen && /^[1-9]$/.test(e.key)) {
      const idx = parseInt(e.key, 10) - 1;
      if (state.pickerWindows[idx]) {
        e.preventDefault();
        const winId = state.pickerWindows[idx].windowId;
        closeWindowPicker();
        await invoke('focus_window', { windowId: winId }).catch(() => {});
      }
      return;
    }

    // Ignore shortcuts when typing inside inputs or when Edit/Settings modal is open
    if (isEditModalOpen || isSettingsModalOpen || isPickerOpen) return;
    if (state.mode !== 'switch') return;
    if (e.target && ['INPUT', 'TEXTAREA', 'SELECT'].includes(e.target.tagName)) return;

    // Arrow / Tab spatial navigation
    if (['ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight', 'Tab'].includes(e.key)) {
      e.preventDefault();
      const dir = e.key === 'Tab' && e.shiftKey ? 'ShiftTab' : e.key;
      const unpinnedCount = hasVisibleUnpinnedBar() ? state.snapshot.unpinnedWindows.length : 0;
      state.kbSelection = H.computeNextKeyboardSelection(
        state.kbSelection,
        dir,
        state.settings.appList,
        state.settings.rows,
        state.settings.columns,
        unpinnedCount
      );
      renderAll();
      return;
    }

    // Enter / Space activates selected item
    if ((e.key === 'Enter' || e.key === ' ') && state.kbSelection) {
      e.preventDefault();
      if (state.kbSelection.zone === 'grid') {
        await activateGridCell(state.kbSelection.row, state.kbSelection.col, e.shiftKey);
      } else if (state.kbSelection.zone === 'unpinned') {
        const win = state.snapshot.unpinnedWindows[state.kbSelection.index];
        if (win) {
          await invoke('focus_window', { windowId: win.windowId }).catch(() => {});
        }
      }
      return;
    }

    // Single-key Quick Key jump (no Ctrl/Alt/Meta modifiers)
    if (!e.ctrlKey && !e.altKey && !e.metaKey && e.key && e.key.length === 1) {
      const matchedApp = H.findAppByQuickKey(state.settings.appList, e.key);
      if (matchedApp) {
        e.preventDefault();
        await activateGridCell(H.getAppRow(matchedApp), H.getAppCol(matchedApp), e.shiftKey);
      }
    }
  });
}

async function init() {
  initElements();
  await loadSettings();
  setupEventListeners();
  setupTauriListeners();
  await refreshSnapshot();
  syncUiStateToBackend();
}

if (document.readyState === 'loading') {
  document.addEventListener('DOMContentLoaded', init);
} else {
  init();
}
