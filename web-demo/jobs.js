export function createJobs(events, wait = ms => new Promise(resolve => setTimeout(resolve, ms))) {
    let current;
    return {
        async run(name, phase, targets, onFrame) {
            if (current) throw new Error('진행 중인 작업을 먼저 마쳐 주세요.');
            const analysis = phase === 'analyze';
            const job = { name, cancelled: false };
            const steps = analysis ? 5 : name === 'folder:updateIndex' ? 64 : 32;
            current = job;
            try {
                for (let i = 0; i <= steps; i++) {
                    if (job.cancelled) return false;
                    const done = Math.floor(i / steps * targets.length);
                    const target = targets[Math.min(done, targets.length - 1)];
                    const frame = {
                        task: name + ':' + phase, current: done, total: targets.length,
                        progress: Math.round(i / steps * 100),
                        message: (target?.name || String(target || '').split('/').at(-1)) + `  (${done}/${targets.length})`,
                    };
                    if (!onFrame) events.emit('onTaskProgress', frame);
                    onFrame?.(frame, i, steps);
                    if (i < steps) await wait(analysis ? 85 : 115);
                }
                return !job.cancelled;
            } finally {
                current = undefined;
            }
        },
        stop(name) {
            if (!current || (name && current.name !== name)) return { success: false };
            current.cancelled = true;
            return { success: true };
        },
        get active() { return current?.name; },
    };
}
