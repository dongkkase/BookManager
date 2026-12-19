import React from 'react';
import EditorDialog from './EditorDialog';
import { editorText as l } from './labels';

export default function AssetPreviewDialog({ asset, url, sample, insert, close }) {
    return <EditorDialog className="ee-asset-preview" title={l('assetPreview')} onClose={close}
        footer={<>
            <button type="button" className="ee-button" onClick={close}>{l('close')}</button>
            <button type="button" className="ee-button ee-primary" onClick={() => { close(); insert(asset); }}>
                {l(asset.kind === 'font' ? 'useFont' : 'useAsset')}
            </button>
        </>}>
        <div className="ee-asset-sample">
            {asset.kind === 'image' && <img src={url} alt={asset.name} />}
            {asset.kind === 'audio' && <audio src={url} controls preload="metadata" aria-label={asset.name} />}
            {asset.kind === 'font' && <p style={{ fontFamily: `font-${asset.id}` }}>{sample}<br />Aa · 가나다 · 123</p>}
        </div>
        <strong>{asset.name}</strong>
        <p className="ee-muted">{asset.mime} · {asset.size.toLocaleString()} B</p>
    </EditorDialog>;
}
