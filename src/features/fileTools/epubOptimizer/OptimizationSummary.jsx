import React, { useMemo } from 'react';
import { usePreviewRows } from '../../../hooks/usePreviewRows';
import { ToolArtwork, useToolArtwork } from '../../../components/ToolArtwork';
import { formatBytes } from './state';

export function SizeComparison({ original, output, text, projected = false }) {
    const portion = original > 0 ? Math.max(0, Math.min(1, output / original)) : 1;
    return <div className="epub-size-comparison">
        <div><span>{text('originalSize')}</span><strong>{formatBytes(original)}</strong></div>
        <div className="epub-optimizer-projection" aria-hidden="true">
            <span style={{ width: `${portion * 100}%` }} />
        </div>
        <div><span>{text(projected ? 'estimatedSize' : 'actualSize')}</span><strong>{formatBytes(output)}</strong></div>
        <b>{text('sizeRatio', { percent: Math.round((1 - portion) * 1000) / 10 })}</b>
    </div>;
}

export function OptimizationSummary({ summary, text }) {
    const { original, output, items } = summary;
    const { start, end, before, after, viewportProps } = usePreviewRows(items.length, 59);
    const visible = useMemo(() => items.slice(start, end), [items, start, end]);
    const paths = useMemo(() => visible.map(item => item.path), [visible]);
    const artwork = useToolArtwork(paths);
    return <div className="epub-result">
        {original > 0 && <SizeComparison original={original} output={output} text={text} />}
        <div className="epub-outcomes" {...viewportProps} role="list" aria-label={text('results')}>
            {before > 0 && <div aria-hidden="true" style={{ height: before }} />}
            {visible.map((item, index) => <div key={item.path} role="listitem" data-preview-row=""
                aria-posinset={start + index + 1} aria-setsize={items.length}>
                <ToolArtwork src={artwork.get(item.path)?.cover} icon="BookOpen" />
                <div>
                    <strong title={item.path}>{item.name}</strong>
                    <small title={item.backup || item.path}>
                        {item.backup ? `${text('backupPath')} · ${item.backup}` : item.path}
                    </small>
                </div>
                {item.original !== null && <span>{formatBytes(item.original)} → {formatBytes(item.output)}</span>}
                <b data-outcome={item.status}>{text(item.status)}</b>
            </div>)}
            {after > 0 && <div aria-hidden="true" style={{ height: after }} />}
        </div>
    </div>;
}
