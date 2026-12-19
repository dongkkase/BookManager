import React from 'react';
import { motion } from 'motion/react';
import { CoverArtwork } from './CoverArtwork';
import { useReducedMotion } from '../hooks/useReducedMotion';
import workingImage from '../images/app.png';
import workingAnimation from '../images/rainbow cat remix.gif';

export function AppLockOverlay({
    isAppLocked,
    useLibraryScanSlide,
    lockIsLibraryIndexing,
    lockThumbnailItems,
    lockAriaLabel,
    lockCurrentItem,
    lockCurrentItemName,
    lockMessage,
}) {
    const reducedMotion = useReducedMotion();
    const workingSource = reducedMotion ? workingImage : workingAnimation;
    if (!isAppLocked) return null;

    if (useLibraryScanSlide) {
        return (
            <div className="app-library-scan-slide" role="status" aria-live="polite" aria-label={lockAriaLabel}>
                <div className={`app-library-scan-stage ${lockIsLibraryIndexing ? 'is-indexing' : ''}`}>
                    {lockIsLibraryIndexing || reducedMotion || !lockThumbnailItems.length ? (
                        <div className="app-library-indexing-visual">
                            <img className="app-library-indexing-image" src={workingSource} alt="" />
                        </div>
                    ) : (
                        <div className="app-library-scan-rail">
                            {lockThumbnailItems.map(item => (
                                <motion.div
                                    layout="position"
                                    initial={{ x: 96, opacity: 0 }}
                                    animate={{ x: 0, opacity: 1 }}
                                    transition={{ layout: { duration: 0.48, ease: 'easeOut' }, duration: 0.32 }}
                                    className={`app-library-scan-card ${item.src ? '' : 'is-placeholder'}`}
                                    key={item.key || item.src || item.path || item.name}
                                >
                                    <CoverArtwork className="app-library-scan-thumbnail" src={item.src} smooth />
                                    {item.name && (
                                        <span className="app-library-scan-caption" title={item.path || item.name}>
                                            {item.name}
                                        </span>
                                    )}
                                </motion.div>
                            ))}
                        </div>
                    )}
                </div>
                <div className="app-library-scan-info">
                    <span className="app-library-scan-message">{lockMessage}</span>
                    {lockCurrentItem && (
                        <span className="app-library-scan-current" title={lockCurrentItem}>
                            {lockCurrentItemName}
                        </span>
                    )}
                </div>
            </div>
        );
    }

    return (
        <div className="app-lock-screen" role="status" aria-live="polite" aria-label={lockAriaLabel}>
            {lockThumbnailItems.length > 0 ? (
                <div className="app-lock-thumbnail-stage">
                    <div className="app-lock-thumbnail-rail">
                        {lockThumbnailItems.map(item => (
                            <div
                                className={`app-lock-thumbnail-frame ${item.src ? '' : 'is-placeholder'}`}
                                key={item.key || item.src || item.path || item.name}
                            >
                                <CoverArtwork className="app-lock-thumbnail" src={item.src} smooth />
                                {item.name && (
                                    <span className="app-lock-thumbnail-caption" title={item.path || item.name}>
                                        {item.name}
                                    </span>
                                )}
                            </div>
                        ))}
                    </div>
                </div>
            ) : (
                <img className="app-lock-working-image" src={workingSource} alt="" />
            )}
            <span>{lockMessage}</span>
            {lockCurrentItem && (
                <span className="app-lock-current-file" title={lockCurrentItem}>
                    {lockCurrentItemName}
                </span>
            )}
        </div>
    );
}
