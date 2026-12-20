import React, { useRef, useState } from 'react';
import { useFolderCoverPreview } from './FolderCoverPreviewContext';
import { useCoverFadeIn } from '../../hooks/useCoverFadeIn';

function FolderLayerImage({ src }) {
    const imageRef = useRef(null);
    const [loaded, setLoaded] = useState(false);
    const [failed, setFailed] = useState(false);
    useCoverFadeIn(imageRef, src, loaded && !failed);

    return (
        <img
            ref={imageRef}
            src={src}
            alt=""
            loading="lazy"
            decoding="async"
            draggable={false}
            hidden={failed}
            style={{ opacity: 0, transition: 'none' }}
            onLoad={event => {
                if (event.currentTarget.naturalWidth > 0) setLoaded(true);
            }}
            onError={() => setFailed(true)}
        />
    );
}

export function FolderThumbnailLayers({ file }) {
    const preview = useFolderCoverPreview(file);
    const covers = (preview?.folder_covers || []).filter(cover => cover?.cover).slice(0, 2);

    return <>
        {covers.map((cover, index) => (
            <span key={index} className={`folder-cover-layer is-${index ? 'back' : 'middle'}`} aria-hidden="true">
                <FolderLayerImage key={cover.cover} src={cover.cover} />
            </span>
        ))}
    </>;
}
