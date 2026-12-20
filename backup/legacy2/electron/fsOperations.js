import fs from 'node:fs';
import path from 'node:path';
import crypto from 'node:crypto';
import { t as i18nT } from './utils/i18n.js';
import { copyLibraryMovePath } from './libraryMoveCopy.js';

const fsp = fs.promises;

export function saveRenameHistoryFile(historyPath, history, fsImpl = fs) {
  const tempPath = `${historyPath}.${process.pid}.${crypto.randomUUID()}.tmp`;
  try {
    fsImpl.mkdirSync(path.dirname(historyPath), { recursive: true });
    fsImpl.writeFileSync(tempPath, JSON.stringify(history, null, 2), 'utf-8');
    fsImpl.renameSync(tempPath, historyPath);
  } catch (error) {
    try {
      fsImpl.rmSync(tempPath, { force: true });
    } catch {
      // Preserve the original history write error.
    }
    throw error;
  }
}

export async function commitRenameOperation({
  completedMoves = [],
  previousHistory = [],
  nextHistory = [],
  saveHistory,
  syncPathChanges,
  rollbackPathChanges,
}) {
  let historySaved = false;
  try {
    await saveHistory(nextHistory);
    historySaved = true;
    await syncPathChanges(completedMoves);
    return { success: true };
  } catch (error) {
    let rollback = { successCount: 0, errors: [] };
    try {
      rollback = await rollbackPathChanges(completedMoves) || rollback;
    } catch (rollbackError) {
      rollback = { successCount: 0, errors: [rollbackError.message] };
    }
    const rollbackComplete = Number(rollback.successCount || 0) === completedMoves.length;
    let historyRestoreError = null;
    if (historySaved && rollbackComplete) {
      try {
        await saveHistory(previousHistory);
      } catch (restoreError) {
        historyRestoreError = restoreError;
      }
    }
    return {
      success: false,
      error,
      rollback,
      rollbackComplete,
      historyRestoreError,
    };
  }
}

export function reverseRenameMapForCompletedMoves(completedMoves = []) {
  const safeMoves = Array.isArray(completedMoves) ? completedMoves : [];
  return Object.fromEntries(
    [...safeMoves]
      .reverse()
      .filter(move => move?.src && move?.dest)
      .map(move => [move.dest, move.src]),
  );
}

export function appendRenameHistory(history, mapping) {
  const safeHistory = Array.isArray(history) ? history : [];
  if (Object.keys(mapping).length === 0) return safeHistory;
  const next = [
    ...safeHistory,
    {
      timestamp: Date.now(),
      mapping,
    },
  ];
  if (next.length > 10) next.splice(0, next.length - 10);
  return next;
}

export function executeMultiRename(renameMap, history = []) {
  const errors = [];
  let successCount = 0;
  const actualMapping = {};
  const completedMoves = [];

  for (const [oldPath, newPath] of Object.entries(renameMap || {})) {
    try {
      if (!fs.existsSync(oldPath)) {
        errors.push(i18nT('fs_original_missing', [path.basename(oldPath)]));
        continue;
      }
      if (fs.existsSync(newPath) && oldPath.toLowerCase() !== newPath.toLowerCase()) {
        errors.push(i18nT('fs_name_exists', [path.basename(newPath)]));
        continue;
      }
      const recursive = fs.statSync(oldPath).isDirectory();
      fs.renameSync(oldPath, newPath);
      actualMapping[newPath] = oldPath;
      completedMoves.push({ src: oldPath, dest: newPath, recursive });
      successCount++;
    } catch (error) {
      errors.push(i18nT('fs_rename_failed', [path.basename(oldPath), error.message]));
    }
  }

  return {
    success: errors.length === 0,
    successCount,
    errors,
    completedMoves,
    history: appendRenameHistory(history, actualMapping),
  };
}

export function renameFileVersion(stat) {
    return [stat.dev, stat.ino, stat.size, stat.mtimeMs, stat.birthtimeMs].join(':');
}

export function undoRename(history = []) {
  const safeHistory = Array.isArray(history) ? history : [];
  if (safeHistory.length === 0) {
    return {
      success: false,
      successCount: 0,
      errors: [],
      message: i18nT('fs_undo_empty'),
      completedMoves: [],
      history: safeHistory,
    };
  }
  const nextHistory = [...safeHistory];
  const lastRecord = nextHistory.pop();
  const mapping = lastRecord?.mapping || {};
  const mappingEntries = Object.entries(mapping);
  const failedCurrentPaths = new Set();
  const errors = [];
  const completedMoves = [];
  let successCount = 0;

  for (const [currentPath, oldPath] of [...mappingEntries].reverse()) {
    if (fs.existsSync(currentPath)) {
      try {
        if (lastRecord.optimizerVersions) {
            const current = fs.lstatSync(currentPath);
            if (!current.isFile() || renameFileVersion(current) !== lastRecord.optimizerVersions[currentPath]) {
                errors.push(i18nT('fs_restore_failed', [path.basename(currentPath), i18nT('filename_restore_changed')]));
                failedCurrentPaths.add(currentPath);
                continue;
            }
        }
        if (fs.lstatSync(oldPath, { throwIfNoEntry: false })) {
          errors.push(i18nT('fs_restore_exists', [path.basename(oldPath)]));
          failedCurrentPaths.add(currentPath);
          continue;
        }
        const recursive = fs.statSync(currentPath).isDirectory();
        fs.renameSync(currentPath, oldPath);
        completedMoves.push({ src: currentPath, dest: oldPath, recursive });
        successCount++;
      } catch (error) {
        errors.push(i18nT('fs_restore_failed', [path.basename(currentPath), error.message]));
        failedCurrentPaths.add(currentPath);
      }
    } else {
      errors.push(i18nT('fs_file_missing', [path.basename(currentPath)]));
      failedCurrentPaths.add(currentPath);
    }
  }

  const remainingMapping = Object.fromEntries(
    mappingEntries.filter(([currentPath]) => failedCurrentPaths.has(currentPath)),
  );
  if (Object.keys(remainingMapping).length > 0) {
    nextHistory.push({
      ...lastRecord,
      mapping: remainingMapping,
    });
  }

  return {
    success: errors.length === 0,
    successCount,
    errors,
    completedMoves,
    history: nextHistory,
  };
}

function hasFileInTree(rootPath) {
  const entries = fs.readdirSync(rootPath, { withFileTypes: true });
  for (const entry of entries) {
    const entryPath = path.join(rootPath, entry.name);
    if (entry.isDirectory()) {
      if (hasFileInTree(entryPath)) return true;
      continue;
    }
    return true;
  }
  return false;
}

function removeTreeIfNoFiles(rootPath) {
  if (!rootPath || !fs.existsSync(rootPath)) return false;
  const stats = fs.statSync(rootPath);
  if (!stats.isDirectory() || hasFileInTree(rootPath)) return false;
  fs.rmSync(rootPath, { recursive: true, force: false });
  return true;
}

async function pathExists(filePath) {
  try {
    await fsp.access(filePath);
    return true;
  } catch {
    return false;
  }
}

async function hasFileInTreeAsync(rootPath) {
  const entries = await fsp.readdir(rootPath, { withFileTypes: true });
  for (const entry of entries) {
    const entryPath = path.join(rootPath, entry.name);
    if (entry.isDirectory()) {
      if (await hasFileInTreeAsync(entryPath)) return true;
      continue;
    }
    return true;
  }
  return false;
}

export async function removeTreeIfNoFilesAsync(rootPath) {
  if (!rootPath || !(await pathExists(rootPath))) return false;
  const stats = await fsp.stat(rootPath);
  if (!stats.isDirectory() || await hasFileInTreeAsync(rootPath)) return false;
  await fsp.rm(rootPath, { recursive: true, force: false });
  return true;
}

async function mapLimit(items, limit, iterator) {
  const results = new Array(items.length);
  let nextIndex = 0;
  const workers = Array.from({ length: Math.min(limit, items.length) }, async () => {
    while (nextIndex < items.length) {
      const index = nextIndex;
      nextIndex += 1;
      results[index] = await iterator(items[index], index);
    }
  });
  await Promise.all(workers);
  return results;
}

export async function findLibraryMoveConflicts(movePlans = []) {
  const plans = Array.isArray(movePlans) ? movePlans : [];
  const checks = await mapLimit(plans, 64, async (plan, index) => {
    const src = plan?.src;
    const dest = plan?.dest;
    if (!src || !dest || path.normalize(src) === path.normalize(dest)) return null;
    if (!await pathExists(dest)) return null;
    return { index, src, dest };
  });
  return {
    success: true,
    conflicts: checks.filter(Boolean),
  };
}

async function nextAvailableDestination(dest) {
  const ext = path.extname(dest);
  const base = dest.substring(0, dest.length - ext.length);
  let counter = 1;
  while (await pathExists(`${base}_${counter}${ext}`)) counter++;
  return `${base}_${counter}${ext}`;
}

async function movePathAsync(src, dest, onProgress) {
  try {
    await fsp.rename(src, dest);
  } catch (error) {
    if (error.code !== 'EXDEV') throw error;
    if (onProgress) return copyLibraryMovePath(src, dest, onProgress);
    const sourceStats = await fsp.stat(src);
    if (sourceStats.isDirectory()) {
      await fsp.cp(src, dest, { recursive: true });
      await fsp.rm(src, { recursive: true, force: true });
    } else {
      await fsp.copyFile(src, dest);
      await fsp.unlink(src);
    }
  }
}

export async function executeLibraryMoveAsync(movePlans = [], { onProgress } = {}) {
  let successCount = 0;
  let skippedCount = 0;
  const errors = [];
  const completedMoves = [];
  const cleanupRoots = new Set();
    let processedCount = 0;
    let lastProgressAt = 0;
    let lastFile = '';
    const report = (src, dest, copiedBytes = 0, totalBytes = 0, force = false) => {
        if (typeof onProgress !== 'function') return;
        const now = Date.now();
        if (!force && src === lastFile && now - lastProgressAt < 100) return;
        lastProgressAt = now;
        lastFile = src;
        const fraction = totalBytes > 0 ? Math.min(0.999, copiedBytes / totalBytes) : 0;
        try {
            onProgress({
                processedCount, totalCount: movePlans.length, currentFile: src, destinationFile: dest,
                copiedBytes, totalBytes, progress: (processedCount + fraction) / Math.max(1, movePlans.length) * 100,
            });
        } catch { /* Progress listeners must not interrupt file moves. */ }
    };

  for (const plan of movePlans) {
    let { src, dest } = plan;
    report(src, dest, 0, 0, true);
    try {
        if (!await pathExists(src)) continue;

        if (await pathExists(dest) && path.normalize(src) !== path.normalize(dest)) {
          const choice = plan.conflictAction || 'skip';
          if (choice === 'skip') {
            skippedCount++;
            continue;
          }
          if (choice === 'overwrite') {
            try {
              const destinationStats = await fsp.stat(dest);
              if (destinationStats.isDirectory()) {
                await fsp.rm(dest, { recursive: true, force: true });
              } else {
                await fsp.unlink(dest);
              }
            } catch (_error) {
              errors.push(i18nT('fs_delete_existing_failed', [path.basename(dest)]));
              continue;
            }
          } else if (choice === 'rename') {
            dest = await nextAvailableDestination(dest);
          }
        }

        try {
          const destDir = path.dirname(dest);
          await fsp.mkdir(destDir, { recursive: true });
          await movePathAsync(src, dest, typeof onProgress === 'function' ? data => {
              report(data.currentFile, data.destinationFile, data.copiedBytes, data.totalBytes);
          } : undefined);
          successCount++;
          completedMoves.push({ src, dest });
          const cleanupRoot = plan.cleanupRoot;
          if (cleanupRoot && path.normalize(cleanupRoot) === path.normalize(path.dirname(src))) {
            cleanupRoots.add(cleanupRoot);
          }
        } catch (error) {
          errors.push(i18nT('fs_move_failed', [path.basename(src), error.message]));
        }
    } finally {
        processedCount += 1;
        report(src, dest, 0, 0, true);
    }
  }

  for (const cleanupRoot of cleanupRoots) {
    await removeTreeIfNoFilesAsync(cleanupRoot).catch(() => {});
  }

  return {
    successCount,
    skippedCount,
    errors,
    completedMoves,
  };
}

export function executeLibraryMove(movePlans = []) {
  let successCount = 0;
  let skippedCount = 0;
  const errors = [];
  const completedMoves = [];

  for (const plan of movePlans) {
    let { src, dest } = plan;
    if (!fs.existsSync(src)) continue;

    if (fs.existsSync(dest) && path.normalize(src) !== path.normalize(dest)) {
      const choice = plan.conflictAction || 'skip';
      if (choice === 'skip') {
        skippedCount++;
        continue;
      }
      if (choice === 'overwrite') {
        try {
          const destinationStats = fs.statSync(dest);
          if (destinationStats.isDirectory()) {
            fs.rmSync(dest, { recursive: true, force: true });
          } else {
            fs.unlinkSync(dest);
          }
        } catch (_error) {
          errors.push(i18nT('fs_delete_existing_failed', [path.basename(dest)]));
          continue;
        }
      } else if (choice === 'rename') {
        const ext = path.extname(dest);
        const base = dest.substring(0, dest.length - ext.length);
        let counter = 1;
        while (fs.existsSync(`${base}_${counter}${ext}`)) counter++;
        dest = `${base}_${counter}${ext}`;
      }
    }

    try {
      const destDir = path.dirname(dest);
      if (!fs.existsSync(destDir)) fs.mkdirSync(destDir, { recursive: true });
      try {
        fs.renameSync(src, dest);
      } catch (error) {
        if (error.code !== 'EXDEV') throw error;
        const sourceStats = fs.statSync(src);
        if (sourceStats.isDirectory()) {
          fs.cpSync(src, dest, { recursive: true });
          fs.rmSync(src, { recursive: true, force: true });
        } else {
          fs.copyFileSync(src, dest);
          fs.unlinkSync(src);
        }
      }
      successCount++;
      completedMoves.push({ src, dest });
      const cleanupRoot = plan.cleanupRoot;
      if (cleanupRoot && path.normalize(cleanupRoot) === path.normalize(path.dirname(src))) {
        try {
          removeTreeIfNoFiles(cleanupRoot);
        } catch {
          // A non-empty or concurrently changed source folder is intentionally preserved.
        }
      }
    } catch (error) {
      errors.push(i18nT('fs_move_failed', [path.basename(src), error.message]));
    }
  }

  return {
    successCount,
    skippedCount,
    errors,
    completedMoves,
  };
}
