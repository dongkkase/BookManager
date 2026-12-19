import React, { useEffect, useState } from 'react';
import { UiIcon } from './UiIcon';

// Ask the mounted library for already displayed covers. Never extract a file for this decoration.
export function useToolArtwork(visiblePaths) {
    const [artwork, setArtwork] = useState(() => new Map());
    useEffect(() => {
        const refresh = event => {
            if (event && event.detail?.activeTab !== 'tools') return;
            const entries = new Map();
            if (visiblePaths.length) {
                window.dispatchEvent(new CustomEvent('bookmanager:tool-artwork', {
                    detail: { paths: visiblePaths.slice(0, 50), entries },
                }));
            }
            setArtwork(entries);
        };
        refresh();
        window.addEventListener('bookmanager:active-tab-changed', refresh);
        return () => window.removeEventListener('bookmanager:active-tab-changed', refresh);
    }, [visiblePaths]);
    return artwork;
}

export function ToolArtwork({ src, icon = 'FileArchive' }) {
    const [failed, setFailed] = useState(null);
    return src && failed !== src
        ? <img className="tool-file-artwork" src={src} alt="" loading="lazy" decoding="async" onError={() => setFailed(src)} />
        : <span className="tool-file-symbol"><UiIcon name={icon} size={17} /></span>;
}
