import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { execFile } from 'node:child_process';
import { promisify } from 'node:util';
import { detectImageMimeType } from './imageMagic.js';

const execFileAsync = promisify(execFile);
const TARGET_WIDTH = 500;
const MAX_TALL_HEIGHT = 2000;
const LARGE_IMAGE_BYTES = 1024 * 1024;
const WEBP_QUALITY = 82;
const DIRECT_WEBP_EXTENSIONS = new Set(['.jpg', '.jpeg', '.png', '.webp', '.tif', '.tiff']);

function imageDimensions(buffer) {
    const mimeType = detectImageMimeType(buffer);
    let width;
    let height;
    if (mimeType === 'image/png' && buffer.length >= 24) {
        width = buffer.readUInt32BE(16);
        height = buffer.readUInt32BE(20);
    } else if (mimeType === 'image/webp') {
        const chunk = buffer.toString('ascii', 12, 16);
        if (chunk === 'VP8X' && buffer.length >= 30) {
            width = buffer.readUIntLE(24, 3) + 1;
            height = buffer.readUIntLE(27, 3) + 1;
        } else if (chunk === 'VP8L' && buffer.length >= 25 && buffer[20] === 0x2f) {
            const bits = buffer.readUInt32LE(21);
            width = (bits & 0x3fff) + 1;
            height = ((bits >>> 14) & 0x3fff) + 1;
        } else if (chunk === 'VP8 ' && buffer.length >= 30) {
            width = buffer.readUInt16LE(26) & 0x3fff;
            height = buffer.readUInt16LE(28) & 0x3fff;
        }
    } else if (mimeType === 'image/jpeg') {
        let offset = 2;
        while (offset + 4 <= buffer.length) {
            if (buffer[offset++] !== 0xff) break;
            while (buffer[offset] === 0xff) offset += 1;
            const marker = buffer[offset++];
            if (marker === 0xda || marker === 0xd9) break;
            if (marker === 0x01 || (marker >= 0xd0 && marker <= 0xd7)) continue;
            if (offset + 2 > buffer.length) break;
            const length = buffer.readUInt16BE(offset);
            if (length < 2 || offset + length > buffer.length) break;
            if ([0xc0, 0xc1, 0xc2, 0xc3, 0xc5, 0xc6, 0xc7, 0xc9, 0xca, 0xcb, 0xcd, 0xce, 0xcf].includes(marker) && length >= 8) {
                height = buffer.readUInt16BE(offset + 3);
                width = buffer.readUInt16BE(offset + 5);
                break;
            }
            offset += length;
        }
    }
    return width > 0 && height > 0 ? { width, height } : null;
}

function isLargeTallImage(size, byteLength) {
    return size?.width > 0 && size.height >= size.width * 2 && byteLength >= LARGE_IMAGE_BYTES;
}

export function thumbnailResizeSize(size, byteLength) {
    if (!size?.width || !size?.height) return { width: TARGET_WIDTH, height: 0 };
    const scale = isLargeTallImage(size, byteLength)
        ? Math.min(1, TARGET_WIDTH / size.width, MAX_TALL_HEIGHT / size.height)
        : TARGET_WIDTH / size.width;
    return {
        width: Math.max(1, Math.round(size.width * scale)),
        height: Math.max(1, Math.round(size.height * scale)),
    };
}

function smallerThumbnailSize(size, byteLength) {
    const scale = Math.min(0.8, Math.sqrt(LARGE_IMAGE_BYTES * 0.8 / byteLength), MAX_TALL_HEIGHT / size.height);
    return {
        width: Math.max(1, Math.floor(size.width * scale)),
        height: Math.max(1, Math.floor(size.height * scale)),
    };
}

async function encodeWebp(buffer, extension, cwebpExe, resize = null) {
    const directory = await fs.mkdtemp(path.join(os.tmpdir(), 'bookmanager-thumbnail-'));
    const inputPath = path.join(directory, `input${extension}`);
    const outputPath = path.join(directory, 'output.webp');
    try {
        await fs.writeFile(inputPath, buffer);
        const convert = async size => {
            await execFileAsync(cwebpExe, [
                inputPath,
                ...(size ? ['-resize', String(size.width), String(size.height)] : []),
                '-q', String(WEBP_QUALITY), '-metadata', 'none', '-mt', '-quiet', '-o', outputPath,
            ], {
                windowsHide: true,
                timeout: 30000,
                maxBuffer: 2 * 1024 * 1024,
            });
            return fs.readFile(outputPath);
        };
        let encoded = await convert(resize);
        let size = imageDimensions(encoded);
        for (let attempt = 0; attempt < 4 && isLargeTallImage(size, encoded.length); attempt += 1) {
            const nextSize = smallerThumbnailSize(size, encoded.length);
            try {
                const smaller = await convert(nextSize);
                if (smaller.length >= encoded.length) break;
                encoded = smaller;
                size = imageDimensions(encoded);
            } catch (error) {
                console.warn(`[Thumbnail] additional resize failed; using encoded image: ${error.message}`);
                break;
            }
        }
        return { buffer: encoded, extension: '.webp' };
    } finally {
        await fs.rm(directory, { recursive: true, force: true }).catch(() => {});
    }
}

function pngFallback(image, thumbnail, pngBuffer) {
    let size = thumbnail.getSize();
    for (let attempt = 0; attempt < 4 && isLargeTallImage(size, pngBuffer.length); attempt += 1) {
        const nextSize = smallerThumbnailSize(size, pngBuffer.length);
        const smaller = image.resize({ ...nextSize, quality: 'best' });
        const smallerBuffer = smaller.toPNG();
        if (smallerBuffer.length >= pngBuffer.length) break;
        pngBuffer = smallerBuffer;
        size = smaller.getSize();
    }
    return { buffer: pngBuffer, extension: '.png' };
}

export async function encodeLibraryThumbnail(imageBuffer, { imageName = '', cwebpExe, nativeImage } = {}) {
    const sourceExt = path.extname(imageName).toLowerCase();
    if (cwebpExe && DIRECT_WEBP_EXTENSIONS.has(sourceExt)) {
        const size = imageBuffer.length >= LARGE_IMAGE_BYTES ? imageDimensions(imageBuffer) : null;
        const resize = isLargeTallImage(size, imageBuffer.length)
            ? thumbnailResizeSize(size, imageBuffer.length)
            : { width: TARGET_WIDTH, height: 0 };
        try {
            return await encodeWebp(imageBuffer, sourceExt, cwebpExe, resize);
        } catch (error) {
            console.warn(`[Thumbnail] direct cwebp failed; using fallback: ${error.message}`);
        }
    }

    const image = nativeImage.createFromBuffer(imageBuffer);
    if (image.isEmpty()) return null;
    const size = image.getSize();
    if (!size.width || !size.height) return null;
    const thumbnail = image.resize({ ...thumbnailResizeSize(size, imageBuffer.length), quality: 'best' });
    const pngBuffer = thumbnail.toPNG();
    if (cwebpExe) {
        try {
            return await encodeWebp(pngBuffer, '.png', cwebpExe);
        } catch (error) {
            console.warn(`[Thumbnail] cwebp failed; saving PNG fallback: ${error.message}`);
        }
    } else {
        console.warn('[Thumbnail] cwebp executable not found; saving PNG fallback.');
    }
    return pngFallback(image, thumbnail, pngBuffer);
}
