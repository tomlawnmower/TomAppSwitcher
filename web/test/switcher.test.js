const test = require('node:test');
const assert = require('node:assert/strict');
const H = require('../switcher_helpers.js');

test('accessors handle TomAppSwitcher and legacy TomLauncherV2 fields', () => {
  const modern = {
    row: 1,
    col: 2,
    name: 'VS Code',
    launchTarget: 'C:\\Apps\\Code.exe',
    arguments: '--new-window',
    quickKey: 'v',
    matchRule: { executableName: 'Code.exe', appId: 'code', titlePattern: 'Work' }
  };
  assert.equal(H.getAppRow(modern), 1);
  assert.equal(H.getAppCol(modern), 2);
  assert.equal(H.getAppName(modern), 'VS Code');
  assert.equal(H.getAppTarget(modern), 'C:\\Apps\\Code.exe');
  assert.equal(H.getAppQuickKey(modern), 'V');
  assert.deepEqual(H.getAppMatchRule(modern), {
    executableName: 'Code.exe',
    appId: 'code',
    titlePattern: 'Work'
  });

  const legacy = {
    Row: '3',
    Column: '4',
    Name: 'Notepad',
    ShortcutLocation: 'C:\\Windows\\notepad.exe'
  };
  assert.equal(H.getAppRow(legacy), 3);
  assert.equal(H.getAppCol(legacy), 4);
  assert.equal(H.getAppTarget(legacy), 'C:\\Windows\\notepad.exe');
});

test('findAppByQuickKey matches case-insensitively and ignores empty targets', () => {
  const apps = [
    { row: 1, col: 1, name: 'Code', launchTarget: '/usr/bin/code', quickKey: 'C' },
    { row: 1, col: 2, name: 'Broken', launchTarget: '   ', quickKey: 'B' }
  ];

  assert.equal(H.findAppByQuickKey(apps, 'c').name, 'Code');
  assert.equal(H.findAppByQuickKey(apps, 'C').name, 'Code');
  assert.equal(H.findAppByQuickKey(apps, 'b'), null);
  assert.equal(H.findAppByQuickKey(apps, 'x'), null);
});

test('findFirstEmptyCell finds first open slot row-major', () => {
  const apps = [
    { row: 1, col: 1, name: 'A', launchTarget: '/a' },
    { row: 1, col: 2, name: 'B', launchTarget: '/b' }
  ];
  assert.deepEqual(H.findFirstEmptyCell(apps, 2, 2), { row: 2, col: 1 });

  const full = [
    { row: 1, col: 1, name: 'A', launchTarget: '/a' }
  ];
  assert.equal(H.findFirstEmptyCell(full, 1, 1), null);
});

test('moveOrSwapApps moves to empty cell and swaps occupied cells', () => {
  const apps = [
    { row: 1, col: 1, name: 'A', launchTarget: '/a' },
    { row: 2, col: 2, name: 'B', launchTarget: '/b' }
  ];

  H.moveOrSwapApps(apps, 1, 1, 2, 2);
  assert.equal(H.findAppAt(apps, 1, 1).name, 'B');
  assert.equal(H.findAppAt(apps, 2, 2).name, 'A');

  H.moveOrSwapApps(apps, 2, 2, 3, 1);
  assert.equal(H.findAppAt(apps, 2, 2), null);
  assert.equal(H.findAppAt(apps, 3, 1).name, 'A');
});

test('computeNextKeyboardSelection navigates sparse grid and transitions to unpinned strip', () => {
  const apps = [
    { row: 1, col: 1, name: 'A', launchTarget: '/a' },
    { row: 1, col: 3, name: 'B', launchTarget: '/b' },
    { row: 3, col: 2, name: 'C', launchTarget: '/c' }
  ];

  // Initial selection -> first populated cell (1, 1)
  let sel = H.computeNextKeyboardSelection(null, 'ArrowRight', apps, 4, 4, 2);
  assert.deepEqual(sel, { zone: 'grid', row: 1, col: 1 });

  // ArrowRight skips empty (1,2) -> lands on (1,3)
  sel = H.computeNextKeyboardSelection(sel, 'ArrowRight', apps, 4, 4, 2);
  assert.deepEqual(sel, { zone: 'grid', row: 1, col: 3 });

  // ArrowDown jumps to closest populated cell on next non-empty row -> (3,2)
  sel = H.computeNextKeyboardSelection(sel, 'ArrowDown', apps, 4, 4, 2);
  assert.deepEqual(sel, { zone: 'grid', row: 3, col: 2 });

  // ArrowDown past bottom row enters unpinned running apps strip at index 0
  sel = H.computeNextKeyboardSelection(sel, 'ArrowDown', apps, 4, 4, 2);
  assert.deepEqual(sel, { zone: 'unpinned', index: 0 });

  // ArrowRight inside unpinned strip moves to index 1
  sel = H.computeNextKeyboardSelection(sel, 'ArrowRight', apps, 4, 4, 2);
  assert.deepEqual(sel, { zone: 'unpinned', index: 1 });

  // ArrowUp from unpinned strip returns to last populated grid cell
  sel = H.computeNextKeyboardSelection(sel, 'ArrowUp', apps, 4, 4, 2);
  assert.deepEqual(sel, { zone: 'grid', row: 3, col: 2 });
});

test('handleEscapeAction respects overlay close priority', () => {
  assert.equal(
    H.handleEscapeAction({ isPickerOpen: true, isContextMenuOpen: true, isEditModalOpen: false, isSettingsModalOpen: false }),
    'close_picker'
  );
  assert.equal(
    H.handleEscapeAction({ isPickerOpen: false, isContextMenuOpen: true, isEditModalOpen: false, isSettingsModalOpen: false }),
    'close_context_menu'
  );
  assert.equal(
    H.handleEscapeAction({ isPickerOpen: false, isContextMenuOpen: false, isEditModalOpen: true, isSettingsModalOpen: false }),
    'close_edit_modal'
  );
  assert.equal(
    H.handleEscapeAction({ isPickerOpen: false, isContextMenuOpen: false, isEditModalOpen: false, isSettingsModalOpen: true }),
    'close_settings_modal'
  );
  assert.equal(
    H.handleEscapeAction({ isPickerOpen: false, isContextMenuOpen: false, isEditModalOpen: false, isSettingsModalOpen: false }),
    'hide_window'
  );
});

test('DPI coordinate conversion and theme color helpers', () => {
  assert.deepEqual(H.convertPhysicalToLogicalPosition({ x: 300, y: 150 }, 1.5), { x: 200, y: 100 });
  assert.equal(H.convertPhysicalToLogicalPosition(null, 1.5), null);

  const res = H.resolveThemeChangeColors('dark', 'light', '#1f2430', '#ff0000');
  assert.equal(res.cellColor, '#f1f5f9');
  assert.equal(res.highlightColor, '#ff0000');
});

test('defaultQuickKeyForCell maps 4x4 grid to 1234 / QWER / ASDF / ZXCV', () => {
  const expected = [
    ['1', '2', '3', '4'],
    ['Q', 'W', 'E', 'R'],
    ['A', 'S', 'D', 'F'],
    ['Z', 'X', 'C', 'V']
  ];

  for (let r = 1; r <= 4; r++) {
    for (let c = 1; c <= 4; c++) {
      assert.equal(H.defaultQuickKeyForCell(r, c), expected[r - 1][c - 1]);
    }
  }
  assert.equal(H.defaultQuickKeyForCell(5, 1), '');
  assert.equal(H.defaultQuickKeyForCell(1, 5), '');
});

test('getAvailableDefaultQuickKey skips keys already assigned to another cell', () => {
  const apps = [
    { row: 2, col: 2, name: 'Custom', launchTarget: '/a', quickKey: '1' }
  ];
  assert.equal(H.getAvailableDefaultQuickKey(apps, 1, 1), '');
  assert.equal(H.getAvailableDefaultQuickKey(apps, 1, 2), '2');
});

test('moveOrSwapApps keeps spatial default quick keys aligned while preserving custom keys', () => {
  const apps = [
    { row: 1, col: 1, name: 'A', launchTarget: '/a', quickKey: '1' },
    { row: 2, col: 1, name: 'B', launchTarget: '/b', quickKey: 'Q' },
    { row: 3, col: 1, name: 'CustomKeyApp', launchTarget: '/c', quickKey: '9' }
  ];

  // Swapping two cells with default keys keeps (1,1)->1 and (2,1)->Q
  H.moveOrSwapApps(apps, 1, 1, 2, 1);
  assert.equal(H.findAppAt(apps, 1, 1).name, 'B');
  assert.equal(H.findAppAt(apps, 1, 1).quickKey, '1');
  assert.equal(H.findAppAt(apps, 2, 1).name, 'A');
  assert.equal(H.findAppAt(apps, 2, 1).quickKey, 'Q');

  // Moving a cell with default key 'Q' from (2,1) to empty (4,4) updates it to 'V'
  H.moveOrSwapApps(apps, 2, 1, 4, 4);
  assert.equal(H.findAppAt(apps, 4, 4).quickKey, 'V');

  // Moving a cell with custom key '9' preserves '9'
  H.moveOrSwapApps(apps, 3, 1, 4, 1);
  assert.equal(H.findAppAt(apps, 4, 1).quickKey, '9');
});

test('pinRunningWindowToCell pins into empty cell with default quick key and replaces occupied cell preserving its key', () => {
  const apps = [];
  const win1 = {
    windowId: '100',
    appName: 'Code',
    title: 'TomAppSwitcher - Visual Studio Code',
    executablePath: 'C:\\Apps\\Code.exe',
    appId: 'code'
  };

  // Drop into empty cell (2, 3) -> gets default quick key 'E'
  const pinned = H.pinRunningWindowToCell(apps, win1, 2, 3);
  assert.equal(pinned.row, 2);
  assert.equal(pinned.col, 3);
  assert.equal(pinned.name, 'Code');
  assert.equal(pinned.launchTarget, 'C:\\Apps\\Code.exe');
  assert.equal(pinned.quickKey, 'E');
  assert.equal(pinned.matchRule.executableName, 'Code.exe');
  assert.equal(pinned.matchRule.appId, 'code');

  // Customize quick key on (2, 3), then drop another running app onto (2, 3) -> replaces app & keeps quick key
  pinned.quickKey = '9';
  const win2 = {
    windowId: '200',
    appName: 'Firefox',
    title: 'Mozilla Firefox',
    executablePath: 'C:\\Apps\\firefox.exe',
    appId: 'firefox'
  };
  const replaced = H.pinRunningWindowToCell(apps, win2, 2, 3);
  assert.equal(apps.length, 1);
  assert.equal(replaced.name, 'Firefox');
  assert.equal(replaced.launchTarget, 'C:\\Apps\\firefox.exe');
  assert.equal(replaced.quickKey, '9');
});

test('formatRecordedHotkeyEvent handles modifier preview, combos, standalone F-keys, bare-key rejection, and Esc cancel', () => {
  // Bare Escape cancels recording
  assert.deepEqual(
    H.formatRecordedHotkeyEvent({ key: 'Escape', code: 'Escape', ctrlKey: false, altKey: false, shiftKey: false, metaKey: false }),
    { status: 'cancel' }
  );

  // Holding modifiers shows live preview
  assert.deepEqual(
    H.formatRecordedHotkeyEvent({ key: 'Control', code: 'ControlLeft', ctrlKey: true, altKey: true, shiftKey: false, metaKey: false }),
    { status: 'modifiers', preview: 'Ctrl+Alt+…' }
  );

  // Alt+Space records cleanly
  assert.deepEqual(
    H.formatRecordedHotkeyEvent({ key: ' ', code: 'Space', ctrlKey: false, altKey: true, shiftKey: false, metaKey: false }),
    { status: 'recorded', modifier: 'Alt', key: 'Space', display: 'Alt+Space' }
  );

  // Ctrl+Shift+KeyK records cleanly
  assert.deepEqual(
    H.formatRecordedHotkeyEvent({ key: 'K', code: 'KeyK', ctrlKey: true, altKey: false, shiftKey: true, metaKey: false }),
    { status: 'recorded', modifier: 'Ctrl+Shift', key: 'K', display: 'Ctrl+Shift+K' }
  );

  // Alt+Backquote records cleanly
  assert.deepEqual(
    H.formatRecordedHotkeyEvent({ key: '`', code: 'Backquote', ctrlKey: false, altKey: true, shiftKey: false, metaKey: false }),
    { status: 'recorded', modifier: 'Alt', key: 'Backquote', display: 'Alt+Backquote' }
  );

  // Standalone F-key is allowed
  assert.deepEqual(
    H.formatRecordedHotkeyEvent({ key: 'F9', code: 'F9', ctrlKey: false, altKey: false, shiftKey: false, metaKey: false }),
    { status: 'recorded', modifier: '', key: 'F9', display: 'F9' }
  );

  // Bare letter without modifiers is rejected
  const bare = H.formatRecordedHotkeyEvent({ key: 'a', code: 'KeyA', ctrlKey: false, altKey: false, shiftKey: false, metaKey: false });
  assert.equal(bare.status, 'invalid');
});
