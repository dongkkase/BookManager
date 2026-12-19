import React, { useMemo, useRef } from 'react';
import { FaIcon } from '../FaIcon';
import { collectionContents } from '../../folderBrowseState';
import { FileGroupToggle } from './FolderBrowseControls.jsx';
import { CoverImage, coverImageKey } from './CoverImage';
import { FolderThumbnailLayers } from './FolderThumbnailLayers';
import { groupFolderFiles } from '../../folderViewState';
import { useFolderGrid } from '../../hooks/useFolderGrid.js';
import { useFileMarquee } from '../../hooks/useFileMarquee';
import { FolderEmptyState } from './FolderEmptyState';
import { ViewerCoverProgress, ViewerStatusBadgeRow } from './ViewerStatusBadges';

/**
 * TileView - 타일 뷰 컴포넌트
 * Python QListView (TileMode) -> React 포트
 * 
 * @param {Object} props
 * @param {string[]} props.files - 파일 데이터 배열
 * @param {string[]} props.selectedFiles - 선택된 파일 경로 배열
 * @param {Function} props.onSelect - 선택 핸들러
 * @param {Object} props.t - 번역 함수
 */
const TileView = ({
  files = [],
  fileData = [],
  groupedData: groupedDataProp,
  selectedFiles = [],
  selectedFileSet,
  activeSelectedPath = '',
  onSelect,
    onToggleGroup,
    fileLookup,
  onOpenFile,
  onDragSelect,
  onFileDragStart,
  onContextMenu,
  onScroll,
  onClearSelection,
  onVisibleFilesChange,
    onFirstRowHeightChange,
    navigationRestore,
    onNavigationRestore,
  sortKey = 'name',
  sortOrder = 'asc',
  groupKey = 'none',
  scale = 50,
  t
	}) => {
	  const containerRef = useRef(null);
	  const rubberSelectRef = useRef({ active: false, moved: false, startX: 0, startY: 0 });
      const selectionBoxRef = useRef(null);
    const items = files.length > 0 ? files : fileData;
  const groups = useMemo(
    () => Array.isArray(groupedDataProp)
      ? groupedDataProp
      : groupFolderFiles(items, groupKey, sortKey, sortOrder, {
          fallbackGroupName: t('folder_group_uncategorized'),
        }),
    [groupedDataProp, groupKey, items, sortKey, sortOrder, t],
  );
  const selectedFileLookup = useMemo(
    () => selectedFileSet instanceof Set ? selectedFileSet : new Set(selectedFiles),
    [selectedFileSet, selectedFiles],
  );
    const {
        layout: virtualLayout, virtualRows, handleGridScroll, columnCount, columnWidth,
        padding, imageWidth, imageHeight, itemHeight,
    } = useFolderGrid({
        containerRef, groups, scale, fileLookup, navigationRestore, onNavigationRestore,
        onScroll, onVisibleFilesChange, onFirstRowHeightChange, tiles: true,
    });

  const formatSize = (bytes) => {
    if (!bytes || bytes === 0) return '-';
    const units = ['B', 'KB', 'MB', 'GB'];
    let size = Number(bytes);
    let unitIndex = 0;
    while (size >= 1024 && unitIndex < units.length - 1) {
      size /= 1024;
      unitIndex++;
    }
    return `${size.toFixed(unitIndex === 0 ? 0 : 1)} ${units[unitIndex]}`;
  };
  const firstValue = (...values) => values.find(value => String(value || '').trim()) || '';
  const compactValues = values => values
    .map(value => String(value || '').trim())
    .filter(Boolean);
  const displayPages = file => firstValue(
    file.page_count,
    file.pages,
    file.metadata?.page_count,
    file.full_meta?.page_count,
  );

	  const handleItemClick = (file, e, index) => {
	    if (rubberSelectRef.current.moved) {
	      rubberSelectRef.current.moved = false;
	      return;
	    }
	    if (e.detail > 0) return;
	    if (!onSelect || !file.path) return;

	    onSelect(file.path, e, index);
      };

      const handleItemDoubleClick = (file, event, index) => {
        if (!file?.path || rubberSelectRef.current.moved) return;
        event.preventDefault();
        onOpenFile?.(file, event, index);
      };

      const handleItemMouseUp = (file, event, index) => {
        if (event.button !== 0 || !onSelect || !file.path) return;
        if (rubberSelectRef.current.moved) return;
	    onSelect(file.path, event, index);
	  };

    const marquee = useFileMarquee({
        stateRef: rubberSelectRef, selectionBoxRef, selectedFileLookup, onDragSelect,
        containerRef, layout: virtualLayout,
    });

  return (
	    <div
	      ref={containerRef}
          className="tile-grid is-virtualized"
            data-navigation-columns={columnCount}
	      onScroll={handleGridScroll}
	      onClick={event => {
	        if (rubberSelectRef.current.moved) {
	          rubberSelectRef.current.moved = false;
	          return;
	        }
	        if (event.target === event.currentTarget) onClearSelection?.();
	      }}
            onMouseDown={marquee.begin}
      style={{
        '--browse-item-height': `${itemHeight}px`,
        '--tile-image-width': `${imageWidth}px`,
        '--tile-image-height': `${imageHeight}px`,
        '--tile-min-column-width': `${columnWidth}px`,
      }}
    >
        <div
          className="folder-virtual-grid-spacer"
          style={{ height: `${virtualLayout.height}px` }}
        >
          {virtualRows.map(row => {
            if (row.type === 'group') {
              return (
                <div
                  key={row.key}
                  className="folder-view-group-header"
                  style={{
                    position: 'absolute',
                    left: `${padding}px`,
                    top: `${row.top}px`,
                    width: `calc(100% - ${padding * 2}px)`,
                    minWidth: 0,
                  }}
                >
                  <FileGroupToggle group={row.group} t={t} onToggle={onToggleGroup} />
                </div>
              );
            }
            const file = row.file;
            const fileIndex = row.fileIndex;
            return (
	            <div
	              key={file.path || fileIndex}
	              data-file-path={file.path}
                  data-file-index={fileIndex}
                  aria-selected={selectedFileLookup.has(file.path)}
                  title={file.name}
                  draggable={!file.collectionId && Boolean(file.full_path || file.path)}
                  className={`tile-item ${selectedFileLookup.has(file.path) ? 'selected' : ''} ${activeSelectedPath === file.path ? 'active-selection' : ''}`}
	              style={{
	                position: 'absolute',
	                left: `${row.left}px`,
	                top: `${row.top}px`,
	                width: `${row.width}px`,
	              }}
                  onMouseUp={(event) => handleItemMouseUp(file, event, fileIndex)}
	              onClick={(event) => handleItemClick(file, event, fileIndex)}
                  onDoubleClick={(event) => handleItemDoubleClick(file, event, fileIndex)}
                  onDragStart={(event) => marquee.drag(event, file, onFileDragStart)}
	              onContextMenu={(event) => onContextMenu?.(event, file, fileIndex)}
	            >
              <div className={`tile-cover-card ${file.isDirectory ? 'folder-item-cover-card' : ''}`}>
                {file.isDirectory && <FolderThumbnailLayers file={file} />}
                <CoverImage
                    file={file}
                    key={coverImageKey(file)}
                    src={file.cover}
                    alt={file.name || ''}
                    className="tile-image"
                    t={t}
                    iconSize={file.isDirectory ? 42 : 30}
                    isDirectory={file.isDirectory}
                    showLoadingIndicator
                />
                {!file.isDirectory && (
                    <ViewerStatusBadgeRow
                        file={file}
                        t={t}
                        className="tile-status-row"
                    />
                )}
                {!file.isDirectory && <ViewerCoverProgress file={file} t={t} />}
              </div>
              {file.isDirectory ? (
                <div className="tile-info">
                    <div className="tile-title">{file.name || '-'}</div>
                    <div className="tile-meta-line">{file.collectionId ? t('reading_lists.collections') : t('folder_item_type')}</div>
                    {file.collectionId ? <div className="tile-summary">{collectionContents(file, t)}</div> : (
                        <div className="tile-summary" title={file.full_path || file.path}>{file.full_path || file.path}</div>
                    )}
                </div>
              ) : (
              <div className="tile-info">
                <div className="tile-title">{file.title || file.name || '-'}</div>
                <div className="tile-meta-line">
                  {compactValues([
                    firstValue(file.writer, file.author, file.creators),
                    file.publisher,
                    file.genre,
                  ]).join(' · ') || '-'}
                </div>
                <div className="tile-meta-line">
                  {compactValues([
                    displayPages(file) ? `${displayPages(file)}p` : '',
                  ]).join('  ·  ') || '-'}
                  {file.rating && (
                    <>
                      <span className="tile-meta-separator"> · </span>
                      <FaIcon name="star" className="tile-rating-star" size={10} /> {file.rating}
                    </>
                  )}
                </div>
                <div className="tile-summary">
                  {firstValue(file.description, file.summary, t('info_no_summary'))}
                </div>
	              </div>
              )}
	            </div>
            );
          })}
        </div>
        {items.length === 0 && (
	        <FolderEmptyState t={t} />
	      )}
	        <div
              ref={selectionBoxRef}
	          className="folder-drag-selection-box"
	          style={{ display: 'none' }}
	        />
	    </div>
  );
};

export { TileView };
export default TileView;
