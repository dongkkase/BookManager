import React, { useMemo } from 'react';
import { UiIcon } from '../../../components/UiIcon';
import { usePreviewRows } from '../../../hooks/usePreviewRows';
import { ToolArtwork, useToolArtwork } from '../../../components/ToolArtwork';
import { formatBytes } from './state';

export function SizeComparison({ original, output, text, estimate }) {
    const lower = estimate?.minSize ?? output;
    const upper = estimate?.maxSize ?? output;
    const portion = original > 0 ? Math.max(0, Math.min(1, lower / original)) : 1;
    const range = formatBytes(lower) !== formatBytes(upper);
    return <div className="epub-size-comparison">
        <div><span>{text('originalSize')}</span><strong>{formatBytes(original)}</strong></div>
        <div className="epub-optimizer-projection" aria-hidden="true">
            <span style={{ width: `${portion * 100}%` }} />
        </div>
        <div className="epub-optimizer-output">
            <span>{text(estimate ? 'estimatedSize' : 'actualSize')}</span>
            <strong>{formatBytes(lower)}{range && ` – ${formatBytes(upper)}`}</strong>
        </div>
        <b>{text(estimate ? 'maximumSaving' : 'sizeRatio', { percent: Math.round((1 - portion) * 1000) / 10 })}</b>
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
                {item.original !== null && <span className="epub-outcome-sizes">{formatBytes(item.original)} <UiIcon name="ArrowRight" size={14} /> {formatBytes(item.output)}</span>}
                <b data-outcome={item.status}>{text(item.status)}</b>
            </div>)}
            {after > 0 && <div aria-hidden="true" style={{ height: after }} />}
        </div>
    </div>;
}
