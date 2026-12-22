// Shared pure helpers for TomAppSwitcher (used in browser UI and Node unit tests)
(function (root, factory) {
  if (typeof module === 'object' && module.exports) {
    module.exports = factory();
  } else {
    root.SwitcherHelpers = factory();
  }
}(typeof globalThis !== 'undefined' ? globalThis : this, function () {

  function getAppTarget(app) {
    if (!app) return '';
    return app.launchTarget || app.shortcutLocation || app.launch_target || app.ShortcutLocation || '';
  }

  function getAppName(app) {
    if (!app) return '';
    return app.name || app.Name || '';
  }

  function getAppImage(app) {
    if (!app) return '';
    return app.imageLocation || app.image_location || app.ImageLocation || '';
  }

  function getAppArguments(app) {
    if (!app) return '';
    return app.arguments || app.Arguments || '';
  }

  function getAppQuickKey(app) {
    if (!app) return '';
    const raw = app.quickKey || app.quick_key || '';
    const trimmed = String(raw).trim().toUpperCase();
    if (!trimmed) return '';
    const ch = trimmed[0];
    return /^[A-Z0-9]$/.test(ch) ? ch : '';
  }

  function getAppMatchRule(app) {
    if (!app || !app.matchRule) {
      return { executableName: '', appId: '', titlePattern: '' };
    }
    return {
      executableName: app.matchRule.executableName || '',
      appId: app.matchRule.appId || '',
      titlePattern: app.matchRule.titlePattern || ''
    };
  }

  function getAppRow(app) {
    if (!app) return -1;
    if (app.row !== undefined && app.row !== null) return Number(app.row);
    if (app.Row !== undefined && app.Row !== null) return Number(app.Row);
    return -1;
  }

  function getAppCol(app) {
    if (!app) return -1;
    if (app.col !== undefined && app.col !== null) return Number(app.col);
    if (app.Column !== undefined && app.Column !== null) return Number(app.Column);
    if (app.column !== undefined && app.column !== null) return Number(app.column);
    return -1;
  }

  const DEFAULT_QUICK_KEYS = [
    ['1', '2', '3', '4'],
    ['Q', 'W', 'E', 'R'],
    ['A', 'S', 'D', 'F'],
    ['Z', 'X', 'C', 'V']
  ];

  function defaultQuickKeyForCell(row, col) {
    const r = Number(row);
    const c = Number(col);
    if (r >= 1 && r <= DEFAULT_QUICK_KEYS.length && c >= 1 && c <= DEFAULT_QUICK_KEYS[r - 1].length) {
      return DEFAULT_QUICK_KEYS[r - 1][c - 1];
    }
    return '';
  }

  function getAvailableDefaultQuickKey(appList, row, col) {
    const candidate = defaultQuickKeyForCell(row, col);
    if (!candidate) return '';
    const taken = (appList || []).some(a =>
      !(getAppRow(a) === Number(row) && getAppCol(a) === Number(col)) &&
      getAppQuickKey(a) === candidate
    );
    return taken ? '' : candidate;
  }

  function findAppAt(appList, row, col) {
    if (!appList) return null;
    return appList.find(a => getAppRow(a) === Number(row) && getAppCol(a) === Number(col)) || null;
  }

  function findAppByQuickKey(appList, keyChar) {
    if (!appList || !keyChar) return null;
    const norm = String(keyChar).trim().toUpperCase();
    if (!norm || norm.length !== 1) return null;
    return appList.find(a => getAppQuickKey(a) === norm && getAppTarget(a).trim() !== '') || null;
  }

  function findFirstEmptyCell(appList, rows, columns) {
    for (let r = 1; r <= rows; r++) {
      for (let c = 1; c <= columns; c++) {
        const existing = findAppAt(appList, r, c);
        if (!existing || !getAppTarget(existing).trim()) {
          return { row: r, col: c };
        }
      }
    }
    return null;
  }

  function moveOrSwapApps(appList, srcRow, srcCol, targetRow, targetCol) {
    if (srcRow === targetRow && srcCol === targetCol) return appList;
    const src = findAppAt(appList, srcRow, srcCol);
    const dst = findAppAt(appList, targetRow, targetCol);
    if (!src) return appList;

    const srcKey = getAppQuickKey(src);
    const srcDefault = defaultQuickKeyForCell(srcRow, srcCol);
    const dstDefault = defaultQuickKeyForCell(targetRow, targetCol);

    if (dst) {
      const dstKey = getAppQuickKey(dst);
      src.row = Number(targetRow);
      src.col = Number(targetCol);
      dst.row = Number(srcRow);
      dst.col = Number(srcCol);

      // Keep spatial default quick keys aligned with their grid slots unless customized
      if (srcKey && srcKey === srcDefault && dstKey === dstDefault) {
        src.quickKey = dstDefault || null;
        dst.quickKey = srcDefault || null;
      }
    } else {
      src.row = Number(targetRow);
      src.col = Number(targetCol);

      if (srcKey && srcKey === srcDefault) {
        const nextKey = getAvailableDefaultQuickKey(appList, targetRow, targetCol);
        src.quickKey = nextKey || null;
      }
    }
    return appList;
  }

  function pinRunningWindowToCell(appList, win, row, col) {
    const r = Number(row);
    const c = Number(col);
    const exePath = (win && win.executablePath) || '';
    const exeName = exePath ? exePath.split(/[\\/]/).pop() : '';
    const displayName = (win && win.appName) || extractFileNameFromPath(exePath) || 'App';
    const matchRule = {
      executableName: exeName || null,
      appId: (win && win.appId) || null,
      titlePattern: null
    };

    let existing = findAppAt(appList, r, c);
    if (existing) {
      const keptKey = getAppQuickKey(existing) || getAvailableDefaultQuickKey(appList, r, c);
      existing.name = displayName;
      existing.launchTarget = exePath;
      existing.arguments = '';
      existing.imageLocation = '';
      existing.quickKey = keptKey || null;
      existing.matchRule = matchRule;
      return existing;
    }

    const defaultKey = getAvailableDefaultQuickKey(appList, r, c);
    const created = {
      row: r,
      col: c,
      name: displayName,
      launchTarget: exePath,
      arguments: '',
      imageLocation: '',
      quickKey: defaultKey || null,
      matchRule
    };
    appList.push(created);
    return created;
  }

  function extractFileNameFromPath(fullPath) {
    if (!fullPath) return '';
    const cleanPath = fullPath.trim().replace(/[\\/]+$/, '');
    let fileName = cleanPath.split(/[\\/]/).pop() || '';
    if (fileName.includes('.')) {
      const extIndex = fileName.lastIndexOf('.');
      if (extIndex > 0) {
        fileName = fileName.substring(0, extIndex);
      }
    }
    return fileName;
  }

  function convertPhysicalToLogicalPosition(pos, scaleFactor = 1) {
    if (!pos || typeof pos.x !== 'number' || typeof pos.y !== 'number') return null;
    const dpi = scaleFactor > 0 ? scaleFactor : 1;
    return { x: pos.x / dpi, y: pos.y / dpi };
  }

  function getThemeDefaultColors(theme) {
    if (theme === 'light') {
      return { cellColor: '#f1f5f9', highlightColor: '#e2e8f0' };
    }
    return { cellColor: '#1f2430', highlightColor: '#2c3344' };
  }

  function normalizeHexColor(val, fallback = '#1f2430') {
    if (!val) return fallback;
    let str = String(val).trim();
    if (!str.startsWith('#')) str = '#' + str;
    if (/^#[0-9a-fA-F]{6}$/.test(str)) return str.toLowerCase();
    if (/^#[0-9a-fA-F]{3}$/.test(str)) {
      const r = str[1], g = str[2], b = str[3];
      return `#${r}${r}${g}${g}${b}${b}`.toLowerCase();
    }
    return fallback;
  }

  function resolveThemeChangeColors(previousTheme, newTheme, currentCellColor, currentHighlightColor) {
    const prevDefaults = getThemeDefaultColors(previousTheme);
    const newDefaults = getThemeDefaultColors(newTheme);

    const normCurrentCell = normalizeHexColor(currentCellColor, prevDefaults.cellColor);
    const normCurrentHighlight = normalizeHexColor(currentHighlightColor, prevDefaults.highlightColor);

    const isCellCustom = normCurrentCell !== prevDefaults.cellColor.toLowerCase();
    const isHighlightCustom = normCurrentHighlight !== prevDefaults.highlightColor.toLowerCase();

    return {
      cellColor: isCellCustom ? normCurrentCell : newDefaults.cellColor,
      highlightColor: isHighlightCustom ? normCurrentHighlight : newDefaults.highlightColor,
      isCellCustom,
      isHighlightCustom
    };
  }

  function clampSettingsValue(val, min, max) {
    const num = parseInt(val, 10);
    if (isNaN(num)) return min;
    return Math.max(min, Math.min(max, num));
  }

  /**
   * Computes the next keyboard selection state across populated static grid cells
   * and the optional unpinned running apps strip.
   *
   * selection: { zone: 'grid', row, col } | { zone: 'unpinned', index } | null
   */
  function computeNextKeyboardSelection(selection, direction, appList, rows, columns, unpinnedCount) {
    const populated = (appList || [])
      .filter(a => {
        const r = getAppRow(a);
        const c = getAppCol(a);
        return r >= 1 && r <= rows && c >= 1 && c <= columns && getAppTarget(a).trim() !== '';
      })
      .map(a => ({ row: getAppRow(a), col: getAppCol(a) }))
      .sort((a, b) => (a.row - b.row) || (a.col - b.col));

    if (populated.length === 0 && unpinnedCount === 0) return null;

    // Initial selection when nothing selected yet
    if (!selection) {
      if (populated.length > 0) {
        return { zone: 'grid', row: populated[0].row, col: populated[0].col };
      }
      return { zone: 'unpinned', index: 0 };
    }

    if (selection.zone === 'unpinned') {
      if (unpinnedCount === 0) {
        return populated.length > 0 ? { zone: 'grid', row: populated[0].row, col: populated[0].col } : null;
      }
      if (direction === 'ArrowRight' || direction === 'Tab') {
        if (selection.index + 1 < unpinnedCount) {
          return { zone: 'unpinned', index: selection.index + 1 };
        }
        return populated.length > 0
          ? { zone: 'grid', row: populated[0].row, col: populated[0].col }
          : { zone: 'unpinned', index: 0 };
      }
      if (direction === 'ArrowLeft' || direction === 'ShiftTab') {
        if (selection.index > 0) {
          return { zone: 'unpinned', index: selection.index - 1 };
        }
        return populated.length > 0
          ? { zone: 'grid', row: populated[populated.length - 1].row, col: populated[populated.length - 1].col }
          : { zone: 'unpinned', index: unpinnedCount - 1 };
      }
      if (direction === 'ArrowUp' && populated.length > 0) {
        const last = populated[populated.length - 1];
        return { zone: 'grid', row: last.row, col: last.col };
      }
      return selection;
    }

    // Currently in grid zone
    const curIdx = populated.findIndex(p => p.row === selection.row && p.col === selection.col);

    if (direction === 'Tab') {
      if (curIdx >= 0 && curIdx + 1 < populated.length) {
        const next = populated[curIdx + 1];
        return { zone: 'grid', row: next.row, col: next.col };
      }
      if (unpinnedCount > 0) return { zone: 'unpinned', index: 0 };
      if (populated.length > 0) return { zone: 'grid', row: populated[0].row, col: populated[0].col };
      return null;
    }

    if (direction === 'ShiftTab') {
      if (curIdx > 0) {
        const prev = populated[curIdx - 1];
        return { zone: 'grid', row: prev.row, col: prev.col };
      }
      if (unpinnedCount > 0) return { zone: 'unpinned', index: unpinnedCount - 1 };
      if (populated.length > 0) {
        const last = populated[populated.length - 1];
        return { zone: 'grid', row: last.row, col: last.col };
      }
      return null;
    }

    if (direction === 'ArrowRight') {
      const sameRowRight = populated.filter(p => p.row === selection.row && p.col > selection.col);
      if (sameRowRight.length > 0) return { zone: 'grid', row: sameRowRight[0].row, col: sameRowRight[0].col };
      if (curIdx >= 0 && curIdx + 1 < populated.length) {
        const next = populated[curIdx + 1];
        return { zone: 'grid', row: next.row, col: next.col };
      }
      return selection;
    }

    if (direction === 'ArrowLeft') {
      const sameRowLeft = populated.filter(p => p.row === selection.row && p.col < selection.col);
      if (sameRowLeft.length > 0) {
        const prev = sameRowLeft[sameRowLeft.length - 1];
        return { zone: 'grid', row: prev.row, col: prev.col };
      }
      if (curIdx > 0) {
        const prev = populated[curIdx - 1];
        return { zone: 'grid', row: prev.row, col: prev.col };
      }
      return selection;
    }

    if (direction === 'ArrowDown') {
      const below = populated.filter(p => p.row > selection.row);
      if (below.length > 0) {
        const nextRow = below[0].row;
        const candidates = below.filter(p => p.row === nextRow);
        candidates.sort((a, b) => Math.abs(a.col - selection.col) - Math.abs(b.col - selection.col));
        return { zone: 'grid', row: candidates[0].row, col: candidates[0].col };
      }
      if (unpinnedCount > 0) {
        return { zone: 'unpinned', index: 0 };
      }
      return selection;
    }

    if (direction === 'ArrowUp') {
      const above = populated.filter(p => p.row < selection.row);
      if (above.length > 0) {
        const prevRow = above[above.length - 1].row;
        const candidates = above.filter(p => p.row === prevRow);
        candidates.sort((a, b) => Math.abs(a.col - selection.col) - Math.abs(b.col - selection.col));
        return { zone: 'grid', row: candidates[0].row, col: candidates[0].col };
      }
      return selection;
    }

    return selection;
  }

  function handleEscapeAction({ isPickerOpen, isContextMenuOpen, isEditModalOpen, isSettingsModalOpen }) {
    if (isPickerOpen) return 'close_picker';
    if (isContextMenuOpen) return 'close_context_menu';
    if (isEditModalOpen) return 'close_edit_modal';
    if (isSettingsModalOpen) return 'close_settings_modal';
    return 'hide_window';
  }

  function formatHotkeyDisplay(modifier, key) {
    const m = (modifier || '').trim();
    const k = (key || '').trim();
    if (m && k) return `${m}+${k}`;
    return k || m || '';
  }

  const MODIFIER_ONLY_KEYS = new Set([
    'Control', 'Shift', 'Alt', 'Meta', 'OS', 'AltGraph',
    'ControlLeft', 'ControlRight', 'ShiftLeft', 'ShiftRight',
    'AltLeft', 'AltRight', 'MetaLeft', 'MetaRight'
  ]);

  function normalizeRecordedKeyToken(code, key) {
    const c = String(code || '').trim();
    if (/^Key([A-Z])$/.test(c)) return c.slice(3);
    if (/^Digit([0-9])$/.test(c)) return c.slice(5);
    if (/^F([1-9]|1[0-9]|2[0-4])$/.test(c)) return c;
    const knownCodes = new Set([
      'Space', 'Tab', 'Backquote', 'Minus', 'Equal',
      'BracketLeft', 'BracketRight', 'Backslash', 'Semicolon', 'Quote',
      'Comma', 'Period', 'Slash', 'Insert', 'Delete', 'Home', 'End',
      'PageUp', 'PageDown', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight',
      'Enter', 'Backspace', 'CapsLock'
    ]);
    if (knownCodes.has(c)) return c;

    const k = String(key || '').trim();
    if (k === ' ') return 'Space';
    if (k.length === 1 && /^[a-zA-Z0-9]$/.test(k)) return k.toUpperCase();
    if (/^F([1-9]|1[0-9]|2[0-4])$/i.test(k)) return k.toUpperCase();
    if (k === '`' || k === '~') return 'Backquote';
    if (k === 'Tab') return 'Tab';
    return '';
  }

  /**
   * Interprets a KeyboardEvent while recording a global hotkey.
   * Returns one of:
   * - { status: 'cancel' }
   * - { status: 'modifiers', preview: 'Ctrl+Alt+...' }
   * - { status: 'invalid', reason: string }
   * - { status: 'recorded', modifier: string, key: string, display: string }
   */
  function formatRecordedHotkeyEvent(ev) {
    if (!ev) return { status: 'invalid', reason: 'Empty key event.' };

    const mods = [];
    if (ev.ctrlKey) mods.push('Ctrl');
    if (ev.altKey) mods.push('Alt');
    if (ev.shiftKey) mods.push('Shift');
    if (ev.metaKey) mods.push('Super');

    // Bare Escape cancels recording
    if ((ev.key === 'Escape' || ev.code === 'Escape') && mods.length === 0) {
      return { status: 'cancel' };
    }

    // Modifier key pressed by itself -> live preview
    if (MODIFIER_ONLY_KEYS.has(ev.key) || MODIFIER_ONLY_KEYS.has(ev.code)) {
      return {
        status: 'modifiers',
        preview: mods.length > 0 ? `${mods.join('+')}+…` : 'Press key combo…'
      };
    }

    const keyToken = normalizeRecordedKeyToken(ev.code, ev.key);
    if (!keyToken) {
      return { status: 'invalid', reason: `Unsupported key '${ev.key || ev.code}'.` };
    }

    const isFunctionKey = /^F([1-9]|1[0-9]|2[0-4])$/.test(keyToken);
    if (mods.length === 0 && !isFunctionKey) {
      return {
        status: 'invalid',
        reason: 'Include at least one modifier (Alt, Ctrl, Shift, or Super), or use an F-key.'
      };
    }

    const modifier = mods.join('+');
    return {
      status: 'recorded',
      modifier,
      key: keyToken,
      display: formatHotkeyDisplay(modifier, keyToken)
    };
  }

  return {
    DEFAULT_QUICK_KEYS,
    defaultQuickKeyForCell,
    getAvailableDefaultQuickKey,
    getAppTarget,
    getAppName,
    getAppImage,
    getAppArguments,
    getAppQuickKey,
    getAppMatchRule,
    getAppRow,
    getAppCol,
    findAppAt,
    findAppByQuickKey,
    findFirstEmptyCell,
    moveOrSwapApps,
    pinRunningWindowToCell,
    extractFileNameFromPath,
    convertPhysicalToLogicalPosition,
    getThemeDefaultColors,
    normalizeHexColor,
    resolveThemeChangeColors,
    clampSettingsValue,
    computeNextKeyboardSelection,
    handleEscapeAction,
    formatHotkeyDisplay,
    formatRecordedHotkeyEvent
  };
}));
