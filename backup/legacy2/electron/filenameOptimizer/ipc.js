export function registerFilenameOptimizerIpc({ ipcMain, ...history }) {
    const owners = new Map();
    let writing = false;

    ipcMain.handle('tools:filenameOptimizer', async ({ sender }, request) => {
        const { action, operationId } = request || {};
        if (!['scan', 'check', 'apply', 'cancel', 'release'].includes(action)
            || typeof operationId !== 'string' || !/^[\w-]{1,128}$/.test(operationId)) return { code: 'INVALID' };
        let owner = owners.get(sender);
        if (!owner) {
            owner = {};
            owners.set(sender, owner);
            const reset = () => {
                owner.operation?.controller.abort();
                owner.scan = null;
            };
            sender.on('did-navigate', reset);
            sender.once('destroyed', () => {
                reset();
                owners.delete(sender);
            });
        }
        if (action === 'cancel' || action === 'release') {
            if (owner.operation?.id === operationId) owner.operation.controller.abort();
            if (action === 'release' && owner.scan?.id === request.scanId) owner.scan = null;
            return {};
        }
        if (owner.operation || (action === 'apply' && writing)) return { code: 'BUSY' };
        if (action !== 'scan' && (!owner.scan || owner.scan.id !== request.scanId)) return { code: 'RESCAN' };

        const controller = new AbortController();
        const operation = { id: operationId, controller };
        if (action === 'apply') writing = true;
        if (action !== 'check') owner.operation = operation;
        const onProgress = progress => {
            if (!sender.isDestroyed() && !controller.signal.aborted) {
                sender.send('tools:filenameOptimizer:progress', { ...progress, operationId });
            }
        };
        try {
            if (action === 'scan') {
                if (!Array.isArray(request.paths) || !request.paths.length) return { code: 'INVALID' };
                const { scanFilenames } = await import('./scan.js');
                const result = await scanFilenames(request.paths, request.options || {}, { signal: controller.signal, onProgress });
                if (result.cancelled || controller.signal.aborted) return { cancelled: true };
                owner.scan = { id: operationId, rows: new Map(result.rows.map(row => [row.path, row])) };
                return { ...result, scanId: operationId,
                    rows: result.rows.map(({ identity, directoryRealPath, ...row }) => row) };
            }
            const scan = owner.scan;
            const { checkTarget, applyFilenames } = await import('./apply.js');
            if (action === 'check') return await checkTarget(scan.rows.get(request.path), request.newName);
            const result = await applyFilenames(scan.rows, request.items, { ...history, signal: controller.signal, onProgress });
            if (result.rescan && owner.scan === scan) owner.scan = null;
            return result;
        } catch (error) {
            return { code: error.code || 'FAILED', error: error.message };
        } finally {
            if (owner.operation === operation) owner.operation = null;
            if (action === 'apply') writing = false;
        }
    });

    return {
        dispose() {
            for (const owner of owners.values()) owner.operation?.controller.abort();
            owners.clear();
        },
    };
}
