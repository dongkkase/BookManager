import React from 'react';
import { UiIcon } from '../../../components/UiIcon';
import ImageEditorDialog from '../epubEditor/ImageEditorDialog';
import '../epubEditor/epubEditor.css';
import '../epubEditor/dialogs.css';

const icons = {
    close: <UiIcon name="X" size={17} />,
    source: <UiIcon name="Eye" size={15} />,
    rotate: <UiIcon name="RotateCw" size={14} />,
    flipX: <UiIcon name="ArrowLeftRight" size={14} />,
    flipY: <UiIcon name="ArrowLeftRight" className="cover-flip-vertical" size={14} />,
    reset: <UiIcon name="RotateCcw" size={15} />,
    add: <UiIcon name="Plus" size={14} />,
    remove: <UiIcon name="Trash2Outline" size={14} />,
    apply: <UiIcon name="Check" size={15} />,
};

function coverImageBlob(dataUrl) {
    const match = /^data:(image\/[a-z0-9.+-]+);base64,(.+)$/i.exec(dataUrl);
    if (!match) throw Object.assign(new Error(), { code: 'IMAGE_EDIT_RENDER' });
    const binary = atob(match[2]);
    const bytes = new Uint8Array(binary.length);
    for (let index = 0; index < binary.length; index += 1) bytes[index] = binary.charCodeAt(index);
    return new Blob([bytes], { type: match[1] });
}

export default function CoverImageEditorDialog({ image, onApply, onClose, t, formatError }) {
    return <div className="epub-editor-tool cover-editor-image-edit-host"
        onDragEnter={event => { event.preventDefault(); event.stopPropagation(); }}
        onDragOver={event => { event.preventDefault(); event.stopPropagation(); event.dataTransfer.dropEffect = 'none'; }}
        onDrop={event => { event.preventDefault(); event.stopPropagation(); }}>
        <ImageEditorDialog icons={icons} src={image.dataUrl} loadSource={async () => coverImageBlob(image.dataUrl)}
            onApply={onApply} onClose={onClose} applyHint={t('cover_editor_edit_hint')} formatError={formatError}
            outputFormat="auto" maxOutputBytes={16 * 1024 * 1024} limitsHint={t('cover_editor_edit_limits')} />
    </div>;
}
