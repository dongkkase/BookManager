import { Worker } from 'node:worker_threads';
import { randomUUID } from 'node:crypto';
import { planCleanup } from './model.js';
import { planTagAddition } from './addition.js';
import { librariesForPaths, validateScanPaths } from './scope.js';

const failure = code => Object.assign(new Error(code), { code });

export function registerComicTagCleanupIpc({ ipcMain, getLibraries, getDbPath, getRecoveryDirectory = () => null,
    createWorker = data => new Worker(new URL('./worker.js', import.meta.url), { workerData: data }) }) {
    const sessions = new Map();
    const owners = new Set();
    let running;
    const cancel = owner => {
        if (running?.owner !== owner) return { cancelled: false };
        running.worker.postMessage({ type: 'cancel' });
        return { cancelled: true };
    };
    const run = (sender, request) => {
        const worker = createWorker(request);
        const operation = { owner: sender.id, worker };
        running = operation;
        operation.promise = new Promise((resolve, reject) => {
            let settled = false;
            const settle = (error, result) => {
                if (settled) return;
                settled = true;
                if (running === operation) running = null;
                if (error) reject(error);
                else resolve(result);
            };
            worker.on('message', message => {
                if (message.type === 'result') settle(null, message.result);
                if (message.type === 'error') settle(Object.assign(new Error(message.error.error), message.error));
                if (message.type === 'progress' && !sender.isDestroyed()) sender.send('tools:comicTagCleanup:progress', { ...message.progress, operationId: request.operationId });
            });
            worker.once('error', error => settle(error));
            worker.once('exit', () => { if (!settled) settle(failure('TAG_INTERRUPTED')); });
        });
        return operation.promise;
    };
    ipcMain.handle('tools:comicTagCleanup', async (event, request = {}) => {
        try {
            const owner = event.sender.id;
            if (event.sender.isDestroyed()) throw failure('TASK_CANCELLED');
            if (!owners.has(owner)) {
                owners.add(owner);
                const release = () => { sessions.delete(owner); cancel(owner); };
                event.sender.once('destroyed', () => { release(); owners.delete(owner); });
                event.sender.on('did-navigate', release);
            }
            if (request?.action === 'cancel') return cancel(owner);
            if (request?.action === 'close') { sessions.delete(owner); return cancel(owner); }
            if (!request || !['scan', 'preview', 'apply', 'recovery', 'resolveRecovery'].includes(request.action)) throw failure('TAG_INVALID_REQUEST');
            if (running) throw failure('TAG_BUSY');
            if (request.action === 'recovery') return await run(event.sender, {
                action: 'recovery', recoveryDirectory: getRecoveryDirectory(), operationId: request.operationId,
            });
            if (request.action === 'resolveRecovery') {
                if (typeof request.recoveryId !== 'string' || !/^[a-f0-9-]{36}$/i.test(request.recoveryId)) throw failure('TAG_INVALID_REQUEST');
                sessions.delete(owner);
                return await run(event.sender, { action: 'resolveRecovery', recoveryId: request.recoveryId,
                    recoveryDirectory: getRecoveryDirectory(), dbPath: getDbPath(), operationId: request.operationId });
            }
            if (request.action === 'scan') {
                sessions.delete(owner);
                if (request.mode !== undefined && !['add', 'remove'].includes(request.mode)) throw failure('TAG_INVALID_REQUEST');
                const explicitPaths = request.paths !== undefined;
                const roots = validateScanPaths(explicitPaths ? request.paths : request.roots);
                let scope;
                if (!explicitPaths) {
                    const libraries = getLibraries();
                    scope = librariesForPaths(roots, libraries);
                    if (roots.some(root => !libraries.includes(root))) throw failure('TAG_INVALID_SCOPE');
                }
                const session = { roots, libraries: scope || [], mode: request.mode === 'add' ? 'add' : 'remove' };
                sessions.set(owner, session);
                const result = await run(event.sender, { action: 'scan', mode: session.mode, roots, libraries: scope, operationId: request.operationId, recoveryDirectory: getRecoveryDirectory() });
                if (sessions.get(owner) !== session || event.sender.isDestroyed()) throw failure('TASK_CANCELLED');
                Object.assign(session, { files: result.files, tags: result.tags });
                const { files, ...summary } = result;
                return { ...summary, fileCount: files.length };
            }
            const session = sessions.get(owner);
            if (!session?.files || session.libraries.some(root => !getLibraries().includes(root))) throw failure('TAG_RESCAN_REQUIRED');
            if (request.action === 'preview') {
                session.plan = null;
                if (request.backup !== undefined && typeof request.backup !== 'boolean') throw failure('TAG_INVALID_PLAN');
                let plan;
                if (session.mode === 'add') {
                    plan = planTagAddition(session.files, request.additions, { backup: request.backup, autoNumber: request.autoNumber });
                } else {
                    const allowed = new Set(session.tags.map(tag => tag.id));
                    if (!Array.isArray(request.selectedIds) || !request.selectedIds.length || request.selectedIds.some(id => !allowed.has(id))) throw failure('TAG_INVALID_PLAN');
                    plan = planCleanup(session.files, request.selectedIds, { backup: request.backup });
                }
                session.plan = { ...plan, id: randomUUID() };
                const { targets, ...preview } = session.plan;
                return preview;
            }
            if (!session.plan?.count || request.previewId !== session.plan.id) throw failure('TAG_PREVIEW_REQUIRED');
            sessions.delete(owner);
            return await run(event.sender, { action: 'apply', targets: session.plan.targets, dbPath: getDbPath(), operationId: request.operationId,
                recoveryDirectory: getRecoveryDirectory(), backup: session.plan.backup });
        } catch (error) {
            return { error: error.message, code: error.code || 'TAG_FAILED' };
        }
    });
    return {
        async dispose() {
            sessions.clear();
            if (running) { const operation = running; cancel(operation.owner); await operation.promise.catch(() => {}); }
        },
    };
}
