import { useEffect, useRef } from 'react';

const eventName = 'bookmanager:check-guide-navigation';

export function canLeaveForGuide() {
    return window.dispatchEvent(new Event(eventName, { cancelable: true }));
}

// Read drafts only when following a link, never on every keystroke or scroll.
export function useGuideGuard(hasDraft) {
    const latest = useRef(hasDraft);
    latest.current = hasDraft;
    useEffect(() => {
        const check = event => {
            if (!event.defaultPrevented && latest.current()) event.preventDefault();
        };
        window.addEventListener(eventName, check);
        return () => window.removeEventListener(eventName, check);
    }, []);
}
