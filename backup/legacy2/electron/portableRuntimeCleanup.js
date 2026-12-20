import fs from 'node:fs/promises';
import path from 'node:path';
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';

const execFileAsync = promisify(execFile);
const RUNTIME_NAME = /^[a-f0-9]{32}-(?:32|64|arm64)(?:-\d+--?\d+)?$/iu;

export function createPortableRuntimeCleanup({
    platform = process.platform,
    env = process.env,
    execPath = process.execPath,
    isPackaged = false,
    run = execFileAsync,
    readFile = fs.readFile,
    logger = console,
} = {}) {
    let started = false;
    return async () => {
        if (started || platform !== 'win32' || !isPackaged) return;
        const baseDir = env.PORTABLE_EXECUTABLE_DIR;
        const launcher = env.PORTABLE_EXECUTABLE_FILE;
        const winPath = path.win32;
        if (!baseDir || !launcher || !winPath.isAbsolute(baseDir)
            || !winPath.isAbsolute(launcher) || !winPath.isAbsolute(execPath)) return;
        const samePath = (left, right) => winPath.resolve(left).toLowerCase() === winPath.resolve(right).toLowerCase();
        const runtimeDir = winPath.dirname(execPath);
        if (!samePath(winPath.dirname(launcher), baseDir)
            || !samePath(winPath.dirname(runtimeDir), winPath.join(baseDir, 'BookManagerData', 'runtime'))
            || winPath.basename(execPath).toLowerCase() !== 'bookmanager.exe'
            || !RUNTIME_NAME.test(winPath.basename(runtimeDir))) return;

        started = true;
        try {
            // Read through Electron's asar support; PowerShell receives code, never interpolated paths.
            const script = await readFile(new URL('./portable/cleanupRuntime.ps1', import.meta.url), 'utf8');
            const { stdout } = await run('powershell.exe', [
                '-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass',
                '-EncodedCommand', Buffer.from(script, 'utf16le').toString('base64'),
            ], {
                windowsHide: true,
                timeout: 60000,
                maxBuffer: 64 * 1024,
                env: {
                    ...env,
                    BOOKMANAGER_CLEANUP_BASE: baseDir,
                    BOOKMANAGER_CLEANUP_EXE: execPath,
                },
            });
            const result = JSON.parse(stdout.trim());
            if (result.removed || result.failed) {
                logger.info(`[PortableRuntime] Removed ${result.removed} old runtimes; deferred ${result.failed}.`);
            }
            return result;
        } catch (error) {
            // Cleanup is optional maintenance. A later launch will retry remaining generations.
            logger.warn(`[PortableRuntime] Cleanup deferred: ${error.code || error.message}`);
        }
    };
}
