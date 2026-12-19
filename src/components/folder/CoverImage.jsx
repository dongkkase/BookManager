import React, { useEffect, useRef, useState } from 'react';
import { CoverArtwork } from '../CoverArtwork';
import { SmoothCoverImage } from '../SmoothCoverImage';
import { FaIcon } from '../FaIcon';
import { useFolderCoverPreview } from './FolderCoverPreviewContext';
import { useCoverFadeIn } from '../../hooks/useCoverFadeIn';

const LOADED_COVER_SRC_CACHE_LIMIT = 512;
const loadedCoverSrcSet = new Set();

function isCoverSourceLoaded(src = '') {
  return Boolean(src && loadedCoverSrcSet.has(src));
}

function rememberLoadedCoverSource(src = '') {
  if (!src) return;
  if (loadedCoverSrcSet.has(src)) loadedCoverSrcSet.delete(src);
  loadedCoverSrcSet.add(src);
  while (loadedCoverSrcSet.size > LOADED_COVER_SRC_CACHE_LIMIT) {
    loadedCoverSrcSet.delete(loadedCoverSrcSet.keys().next().value);
  }
}

function coverImageKey(file = {}) {
    if (file.isDirectory) {
        // Directory timestamps can arrive separately from the cover file.
        return [file.cover || '', file.cover_file_path || '', file.cover_file_mtime || 0, file.cover_file_size || 0].join('|');
    }
  return [
    file.cover || '',
    file.mtime ?? file.modified ?? '',
    file.size ?? '',
  ].join('|');
}

function CoverImage({ src: originalSrc, file, alt = '', className = '', t, iconSize = 24, showLoadingIndicator = true, isDirectory = false, showFolderBadge = true }) {
    const previewFile = useFolderCoverPreview(file);
    const src = previewFile?.cover ?? originalSrc;
  const imageRef = useRef(null);
  const [loaded, setLoaded] = useState(() => isCoverSourceLoaded(src));
  const [failed, setFailed] = useState(false);
    useCoverFadeIn(imageRef, src, loaded && !failed);

  useEffect(() => {
    setLoaded(isCoverSourceLoaded(src));
    setFailed(false);
  }, [src]);

  useEffect(() => {
    if (!src || typeof window === 'undefined') return undefined;
    const image = imageRef.current;
    if (!image) return undefined;
    let disposed = false;

    const applyImageState = () => {
      if (disposed || imageRef.current !== image || !image.complete) return;
      if (image.naturalWidth > 0) {
        rememberLoadedCoverSource(src);
        setLoaded(true);
      } else {
        setFailed(true);
      }
    };

    const frameId = window.requestAnimationFrame(applyImageState);
    const eagerTimer = window.setTimeout(() => {
      if (disposed || imageRef.current !== image || image.complete) return;
      if (image.getAttribute('src') !== src) return;
      image.loading = 'eager';
      image.src = src;
    }, 250);

    if (typeof image.decode === 'function') {
      image.decode()
        .then(() => {
          if (!disposed && imageRef.current === image) {
            rememberLoadedCoverSource(src);
            setLoaded(true);
          }
        })
        .catch(applyImageState);
    }

    return () => {
      disposed = true;
      window.cancelAnimationFrame(frameId);
      window.clearTimeout(eagerTimer);
    };
  }, [src]);

  if (!src || failed) {
    return (
      <div className={`${className} folder-cover-placeholder`} title={t(isDirectory ? 'folder_item_type' : 'folder_no_cover')}>
        <CoverArtwork isDirectory={isDirectory} fallbackAlt={t(isDirectory ? 'folder_item_type' : 'folder_no_cover')} smooth />
      </div>
    );
  }

  return (
    <div className={`${className} folder-cover-loading`}>
      {showLoadingIndicator && !loaded && <span className="folder-cover-spinner" aria-hidden="true" />}
      <SmoothCoverImage
        ref={imageRef}
        src={src}
        alt={alt}
        loading="lazy"
        className={loaded ? 'loaded' : ''}
        style={{ opacity: 0, transition: 'none' }}
        onLoad={event => {
          if (event.currentTarget.naturalWidth > 0) {
            rememberLoadedCoverSource(src);
            setLoaded(true);
          }
        }}
        onError={() => setFailed(true)}
      />
        {isDirectory && showFolderBadge && (
            <span className="folder-item-cover-badge" title={t('folder_item_type')}>
                <FaIcon name="folder" size={Math.min(18, Math.max(12, Math.round(iconSize / 2)))} />
            </span>
        )}
    </div>
  );
}

export { CoverImage, coverImageKey };
