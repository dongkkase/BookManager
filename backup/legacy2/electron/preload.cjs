const { contextBridge, ipcRenderer } = require('electron');

// 메인 프로세스로의 IPC 통신 인터페이스
contextBridge.exposeInMainWorld('electronAPI', {
  // 설정 관련
  getConfig: () => ipcRenderer.invoke('config:get'),
    getAppDataPath: () => ipcRenderer.invoke('appData:getPath'),
    openAppDataFolder: () => ipcRenderer.invoke('appData:openFolder'),
    getTelemetryStatus: () => ipcRenderer.invoke('telemetry:status'),
    trackTelemetry: event => ipcRenderer.send('telemetry:event', event),
    reportTelemetryError: error => ipcRenderer.send('telemetry:error', error),
  saveConfig: (config) => ipcRenderer.invoke('config:save', config),
  onOpenSettings: (callback) => {
    const handler = (_, request) => callback(request);
    ipcRenderer.on('app:open-settings', handler);
    return () => ipcRenderer.removeListener('app:open-settings', handler);
  },
    onHistoryNavigation: callback => {
        const handler = (_, direction) => callback(direction);
        ipcRenderer.on('app:history-navigation', handler);
        return () => ipcRenderer.removeListener('app:history-navigation', handler);
    },
  getFileAssociationStatus: () => ipcRenderer.invoke('fileAssociations:getStatus'),
  applyFileAssociations: (extensions) => ipcRenderer.invoke('fileAssociations:apply', extensions),
  openFileAssociationSettings: () => ipcRenderer.invoke('fileAssociations:openSettings'),
  getSupertonicModelStatus: () => ipcRenderer.invoke('tts:supertonicStatus'),
  installSupertonicModel: () => ipcRenderer.invoke('tts:supertonicInstall'),
  onSupertonicModelProgress: (callback) => {
    const handler = (_, progress) => callback(progress);
    ipcRenderer.on('tts:supertonic-progress', handler);
    return () => ipcRenderer.removeListener('tts:supertonic-progress', handler);
  },
  onSupertonicModelStatus: (callback) => {
    const handler = (_, status) => callback(status);
    ipcRenderer.on('tts:supertonic-status', handler);
    return () => ipcRenderer.removeListener('tts:supertonic-status', handler);
  },
  
  // 폰트 관련
  getFontPath: (fontFilename) => ipcRenderer.invoke('font:getPath', fontFilename),
  listBundledFonts: () => ipcRenderer.invoke('font:listBundled'),
  listSystemFonts: () => ipcRenderer.invoke('font:listSystem'),
  
  // 바이너리 도구 관련
  getBinPath: (toolName) => ipcRenderer.invoke('bin:getPath', toolName),
  
  // 사운드 재생
  playSound: (soundFilename) => ipcRenderer.invoke('sound:play', soundFilename),
  listSounds: () => ipcRenderer.invoke('sound:list'),
  
  // 파일/폴더 선택
  selectFolder: (title) => ipcRenderer.invoke('dialog:selectFolder', title),
  selectArchives: (title) => ipcRenderer.invoke('dialog:selectArchives', title),
  chooseMetadataDrop: (options) => ipcRenderer.invoke('dialog:metadataDropChoice', options),
  showMessage: (options) => ipcRenderer.invoke('dialog:message', options),
  chooseLibrarySyncMode: (options) => ipcRenderer.invoke('dialog:librarySyncChoice', options),
  selectFile: (title, filters) => ipcRenderer.invoke('dialog:selectFile', title, filters),
  selectFiles: (title, filters) => ipcRenderer.invoke('dialog:selectFiles', title, filters),
  saveFile: (title, filters, defaultPath) => ipcRenderer.invoke('dialog:saveFile', title, filters, defaultPath),
  loadTextCleanerFile: (filePath) => ipcRenderer.invoke('tools:textCleaner:load', filePath),
  saveTextCleanerFile: (request) => ipcRenderer.invoke('tools:textCleaner:save', request),
    epubEditor: request => ipcRenderer.invoke('tools:epubEditor', request),
    epubOptimizer: request => ipcRenderer.invoke('tools:epubOptimizer', request),
    filenameOptimizer: request => ipcRenderer.invoke('tools:filenameOptimizer', request),
    onFilenameOptimizerProgress: callback => {
        const handler = (_event, progress) => callback(progress);
        ipcRenderer.on('tools:filenameOptimizer:progress', handler);
        return () => ipcRenderer.removeListener('tools:filenameOptimizer:progress', handler);
    },
    comicTagCleanup: request => ipcRenderer.invoke('tools:comicTagCleanup', request),
    onComicTagCleanupProgress: callback => {
        const handler = (_event, progress) => callback(progress);
        ipcRenderer.on('tools:comicTagCleanup:progress', handler);
        return () => ipcRenderer.removeListener('tools:comicTagCleanup:progress', handler);
    },
    onEpubOptimizerProgress: callback => {
        const handler = (_event, progress) => callback(progress);
        ipcRenderer.on('tools:epubOptimizer:progress', handler);
        return () => ipcRenderer.removeListener('tools:epubOptimizer:progress', handler);
    },
    onEpubEditorProgress: callback => {
        const handler = (_, progress) => callback(progress);
        ipcRenderer.on('tools:epubEditor:progress', handler);
        return () => ipcRenderer.removeListener('tools:epubEditor:progress', handler);
    },
    onEpubEditorFlush: callback => {
        const handler = () => callback();
        ipcRenderer.on('tools:epubEditor:flush', handler);
        return () => ipcRenderer.removeListener('tools:epubEditor:flush', handler);
    },
  
  // 파일 시스템
  readDir: (dirPath) => ipcRenderer.invoke('fs:readDir', dirPath),
  getRoots: () => ipcRenderer.invoke('fs:getRoots'),
  getSpecialPaths: () => ipcRenderer.invoke('fs:getSpecialPaths'),
  stat: (filePath) => ipcRenderer.invoke('fs:stat', filePath),
  exists: (filePath) => ipcRenderer.invoke('fs:exists', filePath),
  renameFile: (oldPath, newPath) => ipcRenderer.invoke('fs:rename', oldPath, newPath),
  multiRenameFiles: (renameMap) => ipcRenderer.invoke('fs:multiRename', renameMap),
    undoRename: optimizerId => ipcRenderer.invoke('fs:undoRename', optimizerId),
  deleteFiles: (filePaths) => ipcRenderer.invoke('fs:delete', filePaths),
  openInExplorer: (folderPath) => ipcRenderer.invoke('fs:openInExplorer', folderPath),
  showInFolder: (filePath) => ipcRenderer.invoke('fs:showInFolder', filePath),
  openWithViewer: (viewerPath, filePath) => ipcRenderer.invoke('fs:openWithViewer', viewerPath, filePath),
  openInternalViewer: (filePath) => ipcRenderer.invoke('viewer:open', filePath),
    getReadingStates: (filePaths) => ipcRenderer.invoke('reading:getStates', filePaths),
    updateReadingProgress: (paths, action) => ipcRenderer.invoke('reading:updateProgress', paths, action),
  listRecentReading: (limit) => ipcRenderer.invoke('reading:listRecent', limit),
    readingLists: request => ipcRenderer.invoke('reading:lists', request),
    onReadingListsChanged: callback => {
        const handler = () => callback();
        ipcRenderer.on('reading:listsChanged', handler);
        return () => ipcRenderer.removeListener('reading:listsChanged', handler);
    },
  removeRecentReading: (filePath) => ipcRenderer.invoke('reading:remove', filePath),
  clearRecentReading: () => ipcRenderer.invoke('reading:clear'),
    onRatingsChanged: (callback) => {
        const handler = (_, changes) => callback(changes);
        ipcRenderer.on('rating:changed', handler);
        return () => ipcRenderer.removeListener('rating:changed', handler);
    },
  onRecentReadingChanged: (callback) => {
    const handler = (_, state) => callback(state);
    ipcRenderer.on('reading:changed', handler);
    return () => ipcRenderer.removeListener('reading:changed', handler);
  },
  getAudioMiniPlayerState: () => ipcRenderer.invoke('viewer:getAudioMiniPlayerState'),
  controlAudioMiniPlayer: (command) => ipcRenderer.invoke('viewer:controlAudioMiniPlayer', command),
  onAudioMiniPlayerState: (callback) => {
    const handler = (_, state) => callback(state);
    ipcRenderer.on('viewer:audio-mini-state', handler);
    return () => ipcRenderer.removeListener('viewer:audio-mini-state', handler);
  },
  exportCsv: (filePath, headers, rows) => ipcRenderer.invoke('fs:exportCsv', { filePath, headers, rows }),
  getFilePreview: (filePath, options) => ipcRenderer.invoke('fs:filePreview', filePath, options),
    getFolderDetails: (folderPath, requestId) => ipcRenderer.invoke('fs:folderDetails', folderPath, requestId),
    cancelFolderDetails: requestId => ipcRenderer.invoke('fs:cancelFolderDetails', requestId),
  expandFolderMove: (sourceRoot, destinationRoot) => ipcRenderer.invoke('fs:expandFolderMove', sourceRoot, destinationRoot),
  removeEmptyTree: (rootPath) => ipcRenderer.invoke('fs:removeEmptyTree', rootPath),
  findLibraryMoveConflicts: (movePlans) => ipcRenderer.invoke('fs:findLibraryMoveConflicts', movePlans),
  executeLibraryMove: (movePlans, options) => ipcRenderer.invoke('fs:executeLibraryMove', movePlans, options),
  extractCoreTitle: (filename) => ipcRenderer.invoke('parser:extractCoreTitle', filename),
  
  // 폴더 스캔
  scanFolder: (folderPath, options) => ipcRenderer.invoke('folder:scan', folderPath, options),
    checkFileDuplicates: (files, options) => ipcRenderer.invoke('folder:checkDuplicates', files, options),
    checkMissingVolumes: (libraryFolders, options) => ipcRenderer.invoke('folder:missingVolumes', libraryFolders, options),
  searchLibraryFiles: (query, libraries, options) => ipcRenderer.invoke('folder:searchLibraryFiles', { query, libraries, options }),
  getLibraryTagFacets: (libraries) => ipcRenderer.invoke('folder:getLibraryTagFacets', { libraries }),
  searchLibraryTags: (libraries, selections, matchMode) => ipcRenderer.invoke('folder:searchLibraryTags', { libraries, selections, matchMode }),
  searchLibraryContent: (query, libraries, options) => ipcRenderer.invoke('folder:searchLibraryContent', { query, libraries, options }),
  getContentIndexStatus: (libraries) => ipcRenderer.invoke('folder:getContentIndexStatus', { libraries }),
  startContentIndex: (libraries, options) => ipcRenderer.invoke('folder:startContentIndex', { libraries, options }),
  stopContentIndex: () => ipcRenderer.invoke('folder:stopContentIndex'),
  clearContentIndex: () => ipcRenderer.invoke('folder:clearContentIndex'),
  getLibraryFolderChildren: (libraryPath, parentPath) => ipcRenderer.invoke('folder:getLibraryFolderChildren', libraryPath, parentPath),
  
  // 라이브러리 DB
  initLibrary: (dbPath) => ipcRenderer.invoke('library:init', dbPath),
  queryLibrary: (query, params) => ipcRenderer.invoke('library:query', query, params),
  closeLibrary: () => ipcRenderer.invoke('library:close'),
  
  // 작업 관련
  analyzeOrganizer: (paths, options) => ipcRenderer.invoke('organizer:analyze', paths, options),
  executeOrganizer: (items, options) => ipcRenderer.invoke('organizer:execute', items, options),
  analyzeRenamer: (paths, options) => ipcRenderer.invoke('renamer:analyze', paths, options),
  extractArchiveImage: (filePath, entryPath) => ipcRenderer.invoke('renamer:extractImage', filePath, entryPath),
  executeRenamer: (items, options) => ipcRenderer.invoke('renamer:execute', items, options),
  analyzeMetadata: (paths, options) => ipcRenderer.invoke('metadata:analyze', paths, options),
  loadLatestSeriesMetadata: (criteria) => ipcRenderer.invoke('metadata:latest', criteria),
  loadMetadataCover: (filePath, options) => ipcRenderer.invoke('metadata:cover', filePath, options),
  listMetadataEpubImages: (filePath) => ipcRenderer.invoke('metadata:epubImages', filePath),
  loadMetadataEpubImage: (filePath, entryName) => ipcRenderer.invoke('metadata:epubImage', filePath, entryName),
  loadMetadataImageFile: (filePath) => ipcRenderer.invoke('metadata:imageFile', filePath),
    inspectCoverEditor: filePath => ipcRenderer.invoke('coverEditor:inspect', filePath),
    previewCoverEditorImage: filePath => ipcRenderer.invoke('coverEditor:image', filePath),
    listCoverEditorArchiveImages: request => ipcRenderer.invoke('coverEditor:archiveImages', request),
    previewCoverEditorArchiveThumbnails: request => ipcRenderer.invoke('coverEditor:archiveThumbnails', request),
    previewCoverEditorArchiveImage: request => ipcRenderer.invoke('coverEditor:archiveImage', request),
    searchCoverEditorGoogleImage: request => ipcRenderer.invoke('coverEditor:googleImage', request),
    previewCoverEditorMetadataImage: request => ipcRenderer.invoke('coverEditor:metadataImage', request),
    previewCoverEditorImportedImage: request => ipcRenderer.invoke('coverEditor:importImage', request),
    previewCoverEditorClipboardImage: () => ipcRenderer.invoke('coverEditor:clipboardImage'),
    coverEditorWebSearch: request => ipcRenderer.invoke('coverEditor:webSearch', request),
    onCoverEditorWebSearchState: callback => {
        const listener = (_event, value) => callback(value);
        ipcRenderer.on('coverEditor:webSearchState', listener);
        return () => ipcRenderer.removeListener('coverEditor:webSearchState', listener);
    },
    releaseCoverEditorImages: request => ipcRenderer.invoke('coverEditor:releaseImages', request),
    saveRating: request => ipcRenderer.invoke('rating:save', request),
    applyCoverEditor: request => ipcRenderer.invoke('coverEditor:apply', request),
  exportMetadataCover: (options) => ipcRenderer.invoke('metadata:exportCover', options),
  cacheMetadataRemoteCover: (imageUrl) => ipcRenderer.invoke('metadata:cacheRemoteCover', imageUrl),
  saveMetadata: (items, options) => ipcRenderer.invoke('metadata:save', items, options),
  clearApiCache: () => ipcRenderer.invoke('cache:clearApi'),
  clearDupCache: () => ipcRenderer.invoke('folder:clearDupCache'),
  getLibraryScanStates: (folders) => ipcRenderer.invoke('folder:getLibraryScanStates', folders),
  updateFolderIndex: (folders, options) => ipcRenderer.invoke('folder:updateIndex', folders, options),
  applyLibraryMoveIndex: (payload) => ipcRenderer.invoke('folder:applyLibraryMoveIndex', payload),
  startOrganizeTask: (options) => ipcRenderer.invoke('task:organize:start', options),
  startRenameTask: (options) => ipcRenderer.invoke('task:rename:start', options),
  startExtractTask: (options) => ipcRenderer.invoke('task:extract:start', options),
  stopTask: (taskId) => ipcRenderer.invoke('task:stop', taskId),
  
    getReadiveStatus: () => ipcRenderer.invoke('readive:status'),
    setReadiveLibraries: options => ipcRenderer.invoke('readive:setLibraries', options),
    startReadiveServer: options => ipcRenderer.invoke('readive:start', options),
    stopReadiveServer: () => ipcRenderer.invoke('readive:stop'),
    createReadivePairing: options => ipcRenderer.invoke('readive:pairing', options),
    revokeReadiveDevice: options => ipcRenderer.invoke('readive:revoke', options),
    scanReadiveTransfer: options => ipcRenderer.invoke('readive:scan', options),
    requestReadiveDestinationPage: options => ipcRenderer.invoke('readive:requestDestinationPage', options),
    enqueueReadiveTransfer: options => ipcRenderer.invoke('readive:enqueue', options),
    cancelReadiveTransfer: options => ipcRenderer.invoke('readive:cancel', options),

  // 서버 관련
  startServer: (serverType, options) => ipcRenderer.invoke('server:start', serverType, options),
  stopServer: (serverType) => ipcRenderer.invoke('server:stop', serverType),
  getServerStatus: () => ipcRenderer.invoke('server:status'),
    getServerAddresses: () => ipcRenderer.invoke('server:addresses'),
    setServerAddress: address => ipcRenderer.invoke('server:setAddress', address),
  getReleases: () => ipcRenderer.invoke('releases:list'),
  
  // API 관련
  fetchMetadata: (options) => ipcRenderer.invoke('api:fetch', options),
    searchAuthorProfiles: (name, options) => ipcRenderer.invoke('authors:searchProfiles', name, options),
    openAuthorWebSearch: request => ipcRenderer.invoke('authors:openWebSearch', request),
    cancelAuthorWebSearch: () => ipcRenderer.invoke('authors:cancelWebSearch'),
    saveAuthorProfilePhoto: (profile, options) => ipcRenderer.invoke('authors:saveProfilePhoto', profile, options),
    importAuthorPhoto: (request) => ipcRenderer.invoke('authors:importPhoto', request),
    searchAuthorPhotos: (request) => ipcRenderer.invoke('authors:searchPhotos', request),
    previewAuthorPhoto: (candidateId) => ipcRenderer.invoke('authors:previewPhoto', candidateId),
    selectAuthorPhoto: (request) => ipcRenderer.invoke('authors:selectPhoto', request),
    releaseAuthorPhotos: () => ipcRenderer.invoke('authors:releasePhotos'),
  identifyMetadataCoverTitles: (options) => ipcRenderer.invoke('api:identifyCoverTitles', options),
  translateMetadata: (result) => ipcRenderer.invoke('api:translateMetadata', result),
  fetchRidiBookDetail: (bookId) => ipcRenderer.invoke('api:ridiBookDetail', bookId),
    fetchComicVineCovers: (volumeIds) => ipcRenderer.invoke('api:comicVineCovers', volumeIds),
    fetchComicVineCredits: (volumeId, firstIssueId) => ipcRenderer.invoke('api:comicVineCredits', volumeId, firstIssueId),
    fetchComicVineDetail: (volumeId, options = {}) => ipcRenderer.invoke('api:comicVineDetail', volumeId, options),
  fetchRidiPublishDate: (bookId) => ipcRenderer.invoke('api:ridiPublishDate', bookId),
  fetchImageDataUrl: (url) => ipcRenderer.invoke('api:imageDataUrl', url),
  
  // 파서 관련
  parseFilename: (filename) => ipcRenderer.invoke('parser:parse', filename),
  
  // 이벤트 리스너
  onTaskProgress: (callback) => {
    const handler = (_, data) => callback(data);
    ipcRenderer.on('task:progress', handler);
    return () => ipcRenderer.removeListener('task:progress', handler);
  },
  onContentIndexProgress: (callback) => {
    const handler = (_, data) => callback(data);
    ipcRenderer.on('folder:contentIndexProgress', handler);
    return () => ipcRenderer.removeListener('folder:contentIndexProgress', handler);
  },
  onTaskComplete: (callback) => {
    const handler = (_, data) => callback(data);
    ipcRenderer.on('task:complete', handler);
    return () => ipcRenderer.removeListener('task:complete', handler);
  },
  onTaskError: (callback) => {
    const handler = (_, data) => callback(data);
    ipcRenderer.on('task:error', handler);
    return () => ipcRenderer.removeListener('task:error', handler);
  },
  onServerLog: (callback) => {
    const handler = (_, data) => callback(data);
    ipcRenderer.on('server:log', handler);
    return () => ipcRenderer.removeListener('server:log', handler);
  },
  onLog: (callback) => ipcRenderer.on('log', (_, data) => callback(data)),
  
  onScanProgress: (callback) => {
    const handler = (_, data) => callback(data);
    ipcRenderer.on('scan-progress', handler);
    return () => ipcRenderer.removeListener('scan-progress', handler);
  },
  onFolderFileReady: (callback) => {
    const handler = (_, data) => callback(data);
    ipcRenderer.on('folder:fileReady', handler);
    return () => ipcRenderer.removeListener('folder:fileReady', handler);
  },
  onFolderQuickFiles: (callback) => {
    const handler = (_, data) => callback(data);
    ipcRenderer.on('folder:quickFiles', handler);
    return () => ipcRenderer.removeListener('folder:quickFiles', handler);
  },
  onScanComplete: (callback) => {
    const handler = (_, data) => callback(data);
    ipcRenderer.on('scan-complete', handler);
    return () => ipcRenderer.removeListener('scan-complete', handler);
  },
  onScanError: (callback) => {
    const handler = (_, data) => callback(data);
    ipcRenderer.on('scan-error', handler);
    return () => ipcRenderer.removeListener('scan-error', handler);
  },
  
  // 윈도우 관련
  minimizeWindow: () => ipcRenderer.send('window:minimize'),
  maximizeWindow: () => ipcRenderer.send('window:maximize'),
  isMaximized: () => ipcRenderer.invoke('window:isMaximized'),
  closeWindow: () => ipcRenderer.send('window:close'),
  
  // 시스템 정보
  getSystemInfo: () => ipcRenderer.invoke('system:info'),
  getCPUCores: () => ipcRenderer.invoke('system:cpuCores'),
  
  // 앱 정보
  getAppVersion: () => ipcRenderer.invoke('app:version'),
  installUpdate: (options) => ipcRenderer.invoke('app:installUpdate', options),
    openExternal: (url, options) => ipcRenderer.invoke('app:openExternal', url, options),
    searchEverything: query => ipcRenderer.invoke('app:searchEverything', query),
  relaunchApp: () => ipcRenderer.invoke('app:relaunch'),
  setRuntimeState: (state) => ipcRenderer.send('app:setRuntimeState', state),
});
