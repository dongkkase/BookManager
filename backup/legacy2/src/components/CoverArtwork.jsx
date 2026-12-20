import React, { useId, useState } from 'react';
import { SmoothCoverImage } from './SmoothCoverImage';

function CoverPlaceholder({ isDirectory, label, className }) {
    const face = useId();
    return (
        <svg
            className={`cover-placeholder-image ${className}`.trim()}
            data-artwork={isDirectory ? 'folder' : 'book'}
            viewBox="0 0 200 200"
            role={label ? 'img' : undefined}
            aria-label={label || undefined}
            aria-hidden={!label || undefined}
            focusable="false"
        >
            {label && <title>{label}</title>}
            <defs>
                <linearGradient id={face} x1="0" y1="0" x2="0.3" y2="1">
                    <stop stopColor="var(--art-light)" />
                    <stop offset="1" stopColor="var(--art-shade)" />
                </linearGradient>
            </defs>
            {isDirectory ? (
                <>
                    <path fill="var(--art-shadow)" d="M35 132h130v13q0 10-10 10H45q-10 0-10-10z" />
                    <path fill="var(--art-edge)" d="M33 64q0-10 10-10h33q5 0 9 4l9 10h63q10 0 10 10v62q0 10-10 10H43q-10 0-10-10z" />
                    <rect x="46" y="69" width="107" height="66" rx="5" fill="var(--art-leaf)" transform="rotate(-6 46 69)" />
                    <rect x="43" y="72" width="114" height="60" rx="5" fill="var(--art-paper)" />
                    <path fill="var(--art-edge)" opacity=".22" d="M51 78h97v3H51z" />
                    <path fill={`url(#${face})`} stroke="var(--art-edge)" strokeWidth="1.5" d="M29 94q-1-9 8-9h126q9 0 8 9l-6 48q-1 9-10 9H45q-9 0-10-9z" />
                    <path fill="var(--art-accent)" d="M133 82h14v29l-7-5-7 5z" />
                    <path fill="var(--art-paper)" opacity=".9" d="M49 125h33a2 2 0 0 1 0 4H49a2 2 0 0 1 0-4m0 8h19a2 2 0 0 1 0 4H49a2 2 0 0 1 0-4" />
                </>
            ) : (
                <>
                    <rect x="54" y="49" width="95" height="120" rx="9" fill="var(--art-shadow)" />
                    <path fill="var(--art-edge)" d="M51 65h99v94q0 5-5 5H65q-14 0-14-13z" />
                    <path fill="var(--art-paper)" d="M65 141h80v18H65a9 9 0 0 1 0-18" />
                    <path stroke="var(--art-leaf)" strokeWidth="2" d="M63 153h81" />
                    <path fill={`url(#${face})`} stroke="var(--art-edge)" strokeWidth="1.5" d="M51 151V54q0-14 14-14h79q6 0 6 6v94q0 4-5 4H65q-10 0-14 7Z" />
                    <path stroke="var(--art-edge)" strokeOpacity=".42" strokeWidth="2" d="M67 41v102" />
                    <path fill="var(--art-ribbon)" d="M121 39h15v40l-7.5-6-7.5 6z" />
                    <path fill="var(--art-paper)" d="M91 87q9-1 16 5v21q-8-6-16-5zm35 0q-9-1-16 5v21q8-6 16-5z" />
                </>
            )}
        </svg>
    );
}

export function CoverArtwork(props) {
    return <CoverArtworkSource key={props.src || ''} {...props} />;
}

function CoverArtworkSource({ src = '', alt = '', fallbackAlt = '', className = '', fallbackClassName = className, onLoad, smooth = false, isDirectory = false }) {
    const [failed, setFailed] = useState(false);
    if (!src || failed) {
        return <CoverPlaceholder isDirectory={isDirectory} label={fallbackAlt} className={fallbackClassName} />;
    }
    const ImageComponent = smooth ? SmoothCoverImage : 'img';
    return <ImageComponent src={src} alt={alt} className={className} onLoad={onLoad} onError={() => setFailed(true)} />;
}
