import { app, BrowserWindow, ipcMain, dialog, Tray, Menu, nativeImage, protocol, screen, shell, systemPreferences } from 'electron';
import path from 'path';
import fs from 'fs';
import { fileURLToPath } from 'url';
import { setupIPCHandlers } from './ipcHandlers.js';
import { setupViewerWindowManager } from './viewerWindow.js';
import { ConfigManager } from './configManager.js';
import { setupI18n, t as i18nT } from './utils/i18n.js';
import { resolveWindowState, serializeWindowState } from './windowState.js';
import { createExitDialogOptions, shouldProceedWithExit } from './exitPolicy.js';
import { getSharingServerStatus, stopAllSharingServers } from './servers/sharingServers.js';
import { findBinaryPath } from './binaryPolicy.js';
import {
  resolveApiCoverCacheDir,
  resolveAppDataDir,
  resolveLibraryDbPath,
  resolveThumbnailDir,
} from './dataPaths.js';
import { LibraryDB } from './database/library_db.js';
import { isRegisteredLibraryFile } from './libraryPathScope.js';
import { installConsolePipeGuard } from './utils/consolePipeGuard.js';
import {
  attachWindowSafetyHandlers,
  createProcessFaultReporter,
  installProcessSafetyHandlers,
    isExpectedProcessExit,
} from './processSafety.js';
import { openAssociatedFile } from './associatedFileOpener.js';
import {
  addPendingOpenFiles,
  resolveLaunchFilePaths,
} from './openFileLaunchPolicy.js';
import {
  createFileAssociationManager,
  resolveMacApplicationPath,
} from './fileAssociations.js';
import { setupFileAssociationIPC } from './fileAssociationIpc.js';
import { BoundedMemoryCache } from './boundedMemoryCache.js';
import { installEditorMediaHeaders } from './epubEditor/mediaHeaders.js';
import { configureTelemetry, flushTelemetry, reportTelemetryError } from './telemetry.js';
import { readTelemetryAppVersion, readTelemetryServiceConfig } from './observabilityConfig.js';
import { setupTelemetryIPC } from './observabilityIpc.js';
import { startupPresentation } from './startupPresentation.js';
import { installMacCursorCompat } from './macCursorCompat.js';
import { createPortableRuntimeCleanup } from './portableRuntimeCleanup.js';

installConsolePipeGuard();

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);

let mainWindow = null;
let tray = null;
let configManager = null;
let ipcController = null;
let viewerController = null;
let fileAssociationController = null;
let allowWindowClose = false;
let isShowingExitDialog = false;
let sharingServersStopped = false;
let appQuitRequested = false;
let allowAppQuit = false;
let isFinalizingAppQuit = false;
let isWindowsSessionEnding = false;
let mainWindowReady = false;
let showMainWindowInactiveForInitialFile = false;
let isDrainingOpenFiles = false;
const pendingOpenFiles = [];
const cleanupPortableRuntimes = createPortableRuntimeCleanup({ isPackaged: app.isPackaged });

// 개발 모드 여부
const isDev = process.argv.includes('--dev');
const useUnsafeDevNodeIntegration = isDev && (
  process.env.BOOKMANAGER_UNSAFE_DEV_NODE === '1'
  || process.argv.includes('--unsafe-dev-node')
);
const useDevServer = isDev && process.env.BOOKMANAGER_DEV_LOAD_DIST !== '1';
const APP_NAME = 'BookManager';
const APP_ID = 'com.bookmanager.app';
const DEV_SERVER_URL = process.env.BOOKMANAGER_DEV_SERVER_URL || 'http://127.0.0.1:5173';
const DIST_INDEX_PATH = path.join(__dirname, '..', 'dist', 'index.html');
const THUMBNAIL_MEMORY_CACHE_LIMIT = 256;
const thumbnailMemoryCache = new BoundedMemoryCache({
    maxEntries: THUMBNAIL_MEMORY_CACHE_LIMIT,
    maxBytes: 32 * 1024 * 1024,
    sizeOf: value => value.data.byteLength,
});

// 앱 사용자 데이터 디렉토리
function getUserDataPath() {
  return path.join(app.getPath('userData'));
}

// 리소스 경로 얻기
function getResourcePath(...subPaths) {
  if (isDev) {
    // 개발 모드: 프로젝트 루트의 리소스 폴더 사용
    return path.join(__dirname, '..', ...subPaths);
  } else {
    // 프로덕션 모드: extraResources에 복사된 리소스 사용
    return path.join(process.resourcesPath, ...subPaths);
  }
}

function getAppIconPath() {
  const iconFile = process.platform === 'win32'
    ? 'app.ico'
    : process.platform === 'darwin'
      ? 'app-1024.png'
      : 'app.png';
  const iconPath = getResourcePath('src', 'images', iconFile);
  return fs.existsSync(iconPath) ? iconPath : undefined;
}

// 실행 파일 디렉토리
function getExecutableDir() {
  if (app.isPackaged) {
    return path.dirname(app.getPath('exe'));
  }
  return path.join(__dirname, '..');
}

async function getViewerAudioLibraryRecord(filePath) {
  const db = new LibraryDB({ dbPath: resolveLibraryDbPath(getExecutableDir()) });
  try {
    return await db.getFileInfo(filePath);
  } finally {
    await db.close();
  }
}

function getProcessLogPath() {
  return path.join(resolveAppDataDir(getExecutableDir()), 'process.log');
}

async function recordExternalViewerOpen(filePath, format) {
  let db = null;
  try {
    db = new LibraryDB({ dbPath: resolveLibraryDbPath(getExecutableDir()) });
    const saved = await db.upsertReadingState(filePath, {
      format,
      lastReadAt: Date.now(),
        retainOutsideLibrary: !isRegisteredLibraryFile(filePath, configManager.getConfig()?.libraries),
    });
    if (
      saved
      && mainWindow
      && !mainWindow.isDestroyed()
      && !mainWindow.webContents.isDestroyed()
    ) {
      mainWindow.webContents.send('reading:changed', {
        filePath: saved.filePath,
        itemId: saved.itemId,
        lastReadAt: saved.lastReadAt,
      });
    }
  } catch (error) {
    console.warn(`[ReadingState] Failed to record ${filePath}: ${error.message}`);
  } finally {
    if (db) {
      try {
        await db.close();
      } catch (error) {
        console.warn(`[ReadingState] Failed to close database: ${error.message}`);
      }
    }
  }
}

function focusMainWindow() {
  if (!mainWindow || mainWindow.isDestroyed()) return;
  if (mainWindow.isMinimized()) mainWindow.restore();
  mainWindow.show();
  mainWindow.focus();
}

async function drainPendingOpenFiles() {
  if (isDrainingOpenFiles || !viewerController || !configManager) return;
  isDrainingOpenFiles = true;
  try {
    while (pendingOpenFiles.length > 0) {
      const filePath = pendingOpenFiles.shift();
      try {
        const result = await openAssociatedFile(filePath, {
          getConfig: () => configManager.getConfig(),
          openInternalViewer: targetPath => viewerController.openViewer(targetPath),
          onExternalViewerOpened: recordExternalViewerOpen,
          blockedViewerPaths: [
            app.getPath('exe'),
            process.env.PORTABLE_EXECUTABLE_FILE,
            process.platform === 'darwin' ? resolveMacApplicationPath(app.getPath('exe')) : '',
          ],
        });
        if (!result?.success) {
          console.warn(`[FileAssociation] Could not open ${filePath}: ${result?.code || 'UNKNOWN_ERROR'}`);
          if (result?.code === 'VIEWER_NOT_FOUND' && mainWindow && !mainWindow.isDestroyed()) {
            await dialog.showMessageBox(mainWindow, {
              type: 'error',
              title: APP_NAME,
              message: i18nT('viewer_not_found'),
            });
          }
        }
      } catch (error) {
        reportProcessFault('associated-file-open-failed', error, { filePath });
        if (mainWindow && !mainWindow.isDestroyed()) {
          await dialog.showMessageBox(mainWindow, {
            type: 'error',
            title: APP_NAME,
            message: error?.message || String(error),
          });
        }
      }
    }
  } finally {
    isDrainingOpenFiles = false;
  }
}

function enqueueOpenFiles(filePaths = []) {
  const queuedFileCount = pendingOpenFiles.length;
  addPendingOpenFiles(pendingOpenFiles, filePaths, process.platform);
  if (pendingOpenFiles.length > queuedFileCount && !mainWindowReady) {
    showMainWindowInactiveForInitialFile = true;
  }
  void drainPendingOpenFiles();
}

function launchFilePathsFromArguments(argv, workingDirectory = process.cwd()) {
  return resolveLaunchFilePaths(argv, {
    workingDirectory,
    platform: process.platform,
  });
}

const reportLocalProcessFault = createProcessFaultReporter({
  getLogPath: getProcessLogPath,
});

function isAppShuttingDown() {
    return allowWindowClose || allowAppQuit || isFinalizingAppQuit || isWindowsSessionEnding;
}

function reportProcessFault(eventName, details, context) {
    reportLocalProcessFault(eventName, details, context);
    const processGone = eventName === 'render-process-gone' || eventName === 'child-process-gone';
    const rendererUnresponsive = eventName === 'renderer-unresponsive';
    const mainRendererFault = eventName === 'render-process-gone' || rendererUnresponsive;
    const shuttingDown = isAppShuttingDown();
    if (processGone && isExpectedProcessExit(details, { isShuttingDown: shuttingDown })) return;
    reportTelemetryError(details, {
        source: eventName,
        ...(processGone || rendererUnresponsive ? { app_lifecycle: shuttingDown ? 'quitting' : 'running' } : {}),
        ...(mainRendererFault ? { window_type: 'main' } : {}),
        ...(mainRendererFault && context?.menu !== undefined ? { menu: context.menu } : {}),
        ...(mainRendererFault && context?.task_state !== undefined ? { task_state: context.task_state } : {}),
    });
}

installProcessSafetyHandlers({
  appTarget: app,
  reportFault: reportProcessFault,
});

// 바이너리 도구 경로
async function getBinPath(toolName) {
  return findBinaryPath(toolName, {
    resourcesPath: process.resourcesPath,
    executableDir: getExecutableDir(),
    projectRoot: path.join(__dirname, '..'),
  });
}

// 폰트 경로
function getFontPath(fontFilename) {
  const fontPath = getResourcePath('src', 'fonts', fontFilename);
  if (fs.existsSync(fontPath)) return fontPath;
  const legacyFontPath = path.join(getExecutableDir(), 'fonts', fontFilename);
  if (fs.existsSync(legacyFontPath)) return legacyFontPath;
  return null;
}

function mimeTypeForThumbnail(filePath) {
  const ext = path.extname(filePath).toLowerCase();
  if (ext === '.png') return 'image/png';
  if (ext === '.webp') return 'image/webp';
  if (ext === '.gif') return 'image/gif';
    if (ext === '.bmp') return 'image/bmp';
  if (ext === '.jpg' || ext === '.jpeg') return 'image/jpeg';
  return 'application/octet-stream';
}

async function readCachedThumbnail(thumbnailPath) {
    const stat = await fs.promises.stat(thumbnailPath);
    const cacheKey = `${thumbnailPath}:${stat.mtimeMs}:${stat.size}`;
    return thumbnailMemoryCache.getOrLoad(cacheKey, async () => ({
        data: await fs.promises.readFile(thumbnailPath),
        mimeType: mimeTypeForThumbnail(thumbnailPath),
    }));
}

export function handleBootstrapOpenFile(filePath) {
  enqueueOpenFiles(launchFilePathsFromArguments([filePath]));
}

export function handleBootstrapSecondInstance(commandLine, workingDirectory) {
  const filePaths = launchFilePathsFromArguments(commandLine, workingDirectory);
  if (filePaths.length > 0) {
    enqueueOpenFiles(filePaths);
    return;
  }
  focusMainWindow();
}

if (process.platform === 'win32') {
  enqueueOpenFiles(launchFilePathsFromArguments(process.argv));
}

app.whenReady()
  .then(initializeApp)
  .catch(error => {
    startupPresentation.destroy();
    reportProcessFault('startup-failed', error);
    try {
      dialog.showErrorBox(APP_NAME, error?.message || String(error));
    } catch {
      // The process fault log is the fallback if a native dialog cannot be shown.
    }
    app.quit();
  });

async function initializeApp() {
    startupPresentation.update('loading');
  protocol.handle('bookmanager-thumbnail', async request => {
    const requestUrl = new URL(request.url);
    const requestedName = decodeURIComponent(requestUrl.pathname.slice(1));
    if (!requestedName || path.basename(requestedName) !== requestedName) {
      return new Response('Not found', { status: 404 });
    }
    if (requestUrl.hostname === 'author-photo' && !/^[a-f0-9]{64}\.png$/.test(requestedName)) {
        return new Response('Not found', { status: 404 });
    }
    const cacheDir = requestUrl.hostname === 'author-photo'
        ? path.join(resolveAppDataDir(getExecutableDir()), 'author-photos')
      : requestUrl.hostname === 'api-cover'
      ? resolveApiCoverCacheDir(getExecutableDir())
        : requestUrl.hostname === 'text-cover'
            ? path.join(path.dirname(resolveLibraryDbPath(getExecutableDir())), 'text-thumbnails')
      : resolveThumbnailDir(getExecutableDir());
    const thumbnailPath = path.join(cacheDir, requestedName);
    try {
      const cached = await readCachedThumbnail(thumbnailPath);
      return new Response(cached.data, {
        headers: {
          'Content-Type': cached.mimeType,
          'Cache-Control': 'public, max-age=31536000, immutable',
        },
      });
    } catch {
      return new Response('Not found', { status: 404 });
    }
  });

  const appIconPath = getAppIconPath();
  if (process.platform === 'darwin' && appIconPath) {
    app.dock.setIcon(appIconPath);
  }

  // 설정 관리자 초기화
  configManager = new ConfigManager(getUserDataPath(), getExecutableDir(), {
    useUserData: app.isPackaged && process.platform === 'darwin',
  });
    if (isDev && !app.isPackaged && process.platform === 'darwin') {
        const { shareDevelopmentConfig } = await import('./developmentConfig.js');
        shareDevelopmentConfig(configManager);
    }
  await configManager.initialize();

  // i18n 초기화
  const config = configManager.loadConfig();
    installMacCursorCompat({ app, BrowserWindow, enabled: config.mac_cursor_compatibility });
    configureTelemetry({
        config,
        storageDir: path.dirname(configManager.configPath),
        appVersion: readTelemetryAppVersion(app.getAppPath(), app.getVersion()),
        isPackaged: app.isPackaged,
        serviceConfig: readTelemetryServiceConfig(app.getAppPath()),
    });
    setupTelemetryIPC({ ipcMain, distIndexPath: DIST_INDEX_PATH, devServerUrl: useDevServer ? DEV_SERVER_URL : '' });
  await setupI18n(config?.lang || 'ko');

  // IPC 핸들러 설정
  ipcController = setupIPCHandlers(
    configManager,
    getExecutableDir,
    getResourcePath,
    getBinPath,
    getFontPath,
    {
        getMainWindow: () => mainWindow,
        openViewerPreview: (filePath, onRelease) => viewerController.openPreview(filePath, onRelease),
      onMetadataSaveSuccess: successfulPaths => viewerController?.refreshAudioMetadata?.(successfulPaths),
        withCoverEdit: (filePath, action) => viewerController.withCoverEdit(filePath, action),
        getOpenViewerPaths: () => viewerController?.getOpenViewerPaths() || [],
    },
  );
  viewerController = setupViewerWindowManager({
    isDev: useDevServer,
    devServerUrl: DEV_SERVER_URL,
    distIndexPath: DIST_INDEX_PATH,
    preloadPath: path.join(__dirname, 'viewerPreload.cjs'),
    getIconPath: getAppIconPath,
    getSevenZPath: async () => await getBinPath('7z'),
    getAudioLibraryRecord: getViewerAudioLibraryRecord,
    getLibraryDbPath: () => resolveLibraryDbPath(getExecutableDir()),
    getMainWindow: () => mainWindow,
    isShuttingDown: isAppShuttingDown,
    configManager,
  });
  fileAssociationController = setupFileAssociationIPC({
    ipcMain,
    manager: createFileAssociationManager({
      platform: process.platform,
      systemVersion: process.getSystemVersion?.() || '',
      isPackaged: app.isPackaged,
      env: process.env,
      executablePath: app.getPath('exe'),
      resourcesPath: process.resourcesPath,
      projectRoot: path.join(__dirname, '..'),
      shell,
    }),
    getMainWindow: () => mainWindow,
  });

  // 메인 윈도우 생성
  createMainWindow(config);
  void drainPendingOpenFiles();

  // 트레이 생성
  createTray();
}

function createMainWindow(config) {
    allowWindowClose = false;
  mainWindowReady = false;
  if (useUnsafeDevNodeIntegration) {
    console.warn('[BookManager] Unsafe dev Node integration is enabled for this session.');
  }

  const primaryDisplay = screen.getPrimaryDisplay();
  const windowState = resolveWindowState(
    config,
    screen.getAllDisplays(),
    primaryDisplay.workArea,
  );

  mainWindow = new BrowserWindow({
    ...windowState.bounds,
    minWidth: windowState.minWidth,
    minHeight: windowState.minHeight,
    title: APP_NAME,
    icon: getAppIconPath(),
    frame: true,
    titleBarStyle: 'default',
    autoHideMenuBar: true,
    backgroundColor: '#1b1b1b',
    webPreferences: {
      preload: path.join(__dirname, 'preload.cjs'),
      contextIsolation: !useUnsafeDevNodeIntegration,
      nodeIntegration: useUnsafeDevNodeIntegration,
    },
    show: false,
  });
  if (process.platform !== 'darwin') {
    mainWindow.setMenu(null);
  }
  const windowOwnerId = mainWindow.webContents.id;
    installEditorMediaHeaders(mainWindow.webContents, APP_ID);
  attachWindowSafetyHandlers(mainWindow, {
    reportFault: (eventName, details) => {
        let context;
        if (eventName === 'renderer-unresponsive' || eventName === 'render-process-gone') {
            try {
                const runtimeState = ipcController?.getRuntimeState(windowOwnerId, { allowDefault: false });
                if (runtimeState) {
                    context = {
                        menu: runtimeState.activeTab,
                        task_state: runtimeState.isWorking ? 'busy' : 'idle',
                    };
                }
            } catch {
                // Runtime diagnostics must not prevent reporting the original fault.
            }
        }
        reportProcessFault(eventName, details, context);
    },
    isShuttingDown: isAppShuttingDown,
  });
    mainWindow.webContents.on('will-prevent-unload', () => {
        allowWindowClose = false;
        appQuitRequested = false;
    });
    if (process.platform === 'win32') {
        mainWindow.on('session-end', () => {
            isWindowsSessionEnding = true;
        });
    }
    mainWindow.on('app-command', (_event, command) => {
        const direction = command === 'browser-backward' ? -1 : command === 'browser-forward' ? 1 : 0;
        if (!direction || !mainWindow || mainWindow.webContents.isDestroyed()) return;
        mainWindow.webContents.send('app:history-navigation', direction);
    });
    mainWindow.on('swipe', (_event, swipeDirection) => {
        const direction = swipeDirection === 'left' ? -1 : swipeDirection === 'right' ? 1 : 0;
        if (!direction || !mainWindow || mainWindow.webContents.isDestroyed()) return;
        mainWindow.webContents.send('app:history-navigation', direction);
    });

  // 개발 모드 또는 로컬 파일 로드
  if (isDev) {
    mainWindow.webContents.on('did-fail-load', (_event, errorCode, errorDescription, validatedUrl) => {
      console.error(`[BookManager] Main window failed to load ${validatedUrl}: ${errorCode} ${errorDescription}`);
    });
    mainWindow.webContents.on('did-finish-load', () => {
      console.log('[BookManager] Main window loaded.');
    });
  }

    const loadingWindow = mainWindow;
    const loading = useDevServer ? loadingWindow.loadURL(DEV_SERVER_URL) : loadingWindow.loadFile(DIST_INDEX_PATH);
    loading?.catch(error => {
        if (loadingWindow !== mainWindow || loadingWindow.isDestroyed() || isAppShuttingDown() || error?.code === 'ERR_ABORTED') return;
        startupPresentation.destroy();
        reportProcessFault('startup-failed', error);
        const messages = {
            ko: '화면을 표시하지 못했습니다. 앱을 다시 열어 주세요.',
            en: 'Could not display this screen. Please reopen the app.',
            ja: '画面を表示できませんでした。アプリを開き直してください。',
        };
        dialog.showErrorBox(APP_NAME, messages[config?.language || config?.lang] || messages.ko);
        app.quit();
    });

  if (isDev) {
    mainWindow.show();
    mainWindow.focus();
    mainWindow.webContents.openDevTools();
  }

  mainWindow.once('ready-to-show', () => {
    if (loadingWindow !== mainWindow || loadingWindow.isDestroyed() || isAppShuttingDown()) return;
    const readyWindow = loadingWindow;
    const showInactive = showMainWindowInactiveForInitialFile;
    void startupPresentation.complete({
        mainWindow: readyWindow,
        motionPreference: config?.motion_preference,
        systemPreferences,
        animate: !isDev,
        showMainWindow: () => {
            if (readyWindow.isDestroyed()) return;
            if (windowState.isMaximized) readyWindow.maximize();
            if (!readyWindow.isVisible()) {
                if (showInactive && typeof readyWindow.showInactive === 'function') {
                    readyWindow.showInactive();
                } else {
                    readyWindow.show();
                }
            }
            void cleanupPortableRuntimes();
        },
    });
    mainWindowReady = true;
    showMainWindowInactiveForInitialFile = false;
  });

  mainWindow.on('close', async (event) => {
    if (!mainWindow || mainWindow.isDestroyed()) return;
    if (allowWindowClose) return;

    event.preventDefault();
    if (isShowingExitDialog) return;

    const runtimeState = ipcController?.getRuntimeState(windowOwnerId);
    if (runtimeState?.isWorking) {
      isShowingExitDialog = true;
      try {
        const result = await dialog.showMessageBox(
          mainWindow,
          createExitDialogOptions(runtimeState.language),
        );
        if (!shouldProceedWithExit(result.response)) {
          appQuitRequested = false;
          return;
        }
        ipcController?.cancelAll(windowOwnerId);
        await ipcController?.waitForIdle(windowOwnerId, 30000);
      } catch (error) {
        appQuitRequested = false;
        console.error('App exit confirmation failed:', error);
        return;
      } finally {
        isShowingExitDialog = false;
      }
    }

    if (loadingWindow !== mainWindow || loadingWindow.isDestroyed()) return;
    configManager?.updateConfig(serializeWindowState(mainWindow));
    allowWindowClose = true;
    mainWindow.close();
  });

  mainWindow.on('closed', () => {
    ipcController?.clear(windowOwnerId);
    // 편집기가 beforeunload에서 종료를 취소하면 뷰어와 미니 플레이어를 유지한다.
    viewerController?.prepareForAppQuit?.();
    viewerController?.closeAllWindows?.({ force: true });
    mainWindow = null;
    mainWindowReady = false;
    showMainWindowInactiveForInitialFile = false;
  });
}

function createTray() {
  try {
    const iconPath = getAppIconPath();
    if (!iconPath) throw new Error('Application icon not found');

    if (process.platform === 'darwin') {
      const template = getResourcePath('src', 'images', 'trayTemplate@2x.png');
      const trayIcon = nativeImage.createFromBuffer(fs.readFileSync(template), { scaleFactor: 2 });
      trayIcon.setTemplateImage(true);
      tray = new Tray(trayIcon);
    } else {
      tray = new Tray(iconPath);
    }
  } catch (error) {
    console.warn('Tray icon failed to load, continuing without tray:', error.message);
    return;
  }

  const contextMenu = Menu.buildFromTemplate([
    {
      label: i18nT('tray_open_app', [APP_NAME]),
      click: focusMainWindow,
    },
    { type: 'separator' },
    {
      label: i18nT('tray_quit'),
      click: () => {
        app.quit();
      },
    },
  ]);

  tray.setToolTip(APP_NAME);
  tray.setContextMenu(contextMenu);

  tray.on('click', () => {
    if (mainWindow) {
      if (mainWindow.isVisible() && !mainWindow.isMinimized()) {
        mainWindow.hide();
      } else {
        focusMainWindow();
      }
    }
  });
}

// 앱 종료 처리
app.on('window-all-closed', () => {
    app.quit();
});

app.on('before-quit', async event => {
    if (allowAppQuit) return;

    event.preventDefault();
    if (mainWindow && !mainWindow.isDestroyed()) {
      if (appQuitRequested) return;
      appQuitRequested = true;
      mainWindow.close();
      return;
    }
    if (isFinalizingAppQuit) return;

    isFinalizingAppQuit = true;
    try {
        const status = getSharingServerStatus();
        const hasRunningServer = status.OPDS.running || status.Web.running || status.WebDAV.running;
        if (!sharingServersStopped && hasRunningServer) {
          await stopAllSharingServers(undefined, configManager?.getConfig?.() || {});
        }
        await flushTelemetry(1000);
    } finally {
        sharingServersStopped = true;
        allowAppQuit = true;
        isFinalizingAppQuit = false;
        app.quit();
    }
});

app.on('activate', () => {
    if (isFinalizingAppQuit || allowAppQuit || appQuitRequested) return;
    if (mainWindow && !mainWindow.isDestroyed()) {
        if (mainWindowReady && (mainWindow.isMinimized() || !mainWindow.isVisible())) focusMainWindow();
        return;
    }
    if (configManager && viewerController && BrowserWindow.getAllWindows().length === 0) {
        createMainWindow(configManager.config);
    }
});

app.on('will-quit', () => {
  fileAssociationController?.dispose?.();
  fileAssociationController = null;
  void ipcController?.dispose?.().catch(error => {
    console.warn(`[LibrarySearch] Failed to stop worker: ${error.message}`);
  });
  if (tray) {
    tray.destroy();
    tray = null;
  }
});
