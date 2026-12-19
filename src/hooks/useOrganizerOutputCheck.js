import { useEffect, useMemo, useState } from 'react';
import { checkOrganizerOutputs, organizerOutputPlan } from '../archiveWorkspace.js';

export function useOrganizerOutputCheck(groups, format, platform, deleteOriginal, busy) {
    const plan = useMemo(() => organizerOutputPlan(groups, format, platform, deleteOriginal),
        [groups, format, platform, deleteOriginal]);
    const [result, setResult] = useState(null);

    useEffect(() => {
        if (!plan.outputs.size || busy || !window.electronAPI?.exists) {
            setResult(null);
            return undefined;
        }
        let active = true;
        const timer = setTimeout(async () => {
            try {
                const conflicts = await checkOrganizerOutputs(plan, path => window.electronAPI.exists(path), () => active);
                if (active) setResult({ plan, conflicts });
            } catch {
                if (active) setResult({ plan, conflicts: plan.conflicts, failed: true });
                active = false;
            }
        }, 250);
        return () => {
            active = false;
            clearTimeout(timer);
        };
    }, [plan, busy]);
    const conflicts = result?.plan === plan ? result.conflicts : plan.conflicts;
    return useMemo(() => ({
        entries: [...conflicts],
        volumes: new Set([...conflicts].map(value => value.volume)),
        failed: result?.plan === plan && result.failed,
    }), [plan, conflicts, result]);
}
