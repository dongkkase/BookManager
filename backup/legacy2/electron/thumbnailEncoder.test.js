import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import os from 'node:os';
import path from 'node:path';
import { execFile, spawnSync } from 'node:child_process';
import { promisify } from 'node:util';
import { deflateSync } from 'node:zlib';
import test from 'node:test';
import { findBinaryPath } from './binaryPolicy.js';
import { crc32 } from './core/zipArchive.js';
import { detectImageMimeType } from './imageMagic.js';
import { encodeLibraryThumbnail, thumbnailResizeSize } from './thumbnailEncoder.js';

const cwebpExe = findBinaryPath('cwebp');
const ffmpegExe = findBinaryPath('ffmpeg');
const execFileAsync = promisify(execFile);
const ONE_MIB = 1024 * 1024;

function pngImage(width, height, { noise = false, alpha = false } = {}) {
    const chunk = (name, data) => {
        const body = Buffer.concat([Buffer.from(name), data]);
        const size = Buffer.alloc(4);
        size.writeUInt32BE(data.length);
        const checksum = Buffer.alloc(4);
        checksum.writeUInt32BE(crc32(body));
        return Buffer.concat([size, body, checksum]);
    };
    const header = Buffer.alloc(13);
    header.writeUInt32BE(width, 0);
    header.writeUInt32BE(height, 4);
    header[8] = 8;
    header[9] = alpha ? 6 : 2;
    const stride = width * (alpha ? 4 : 3) + 1;
    const pixels = Buffer.alloc(stride * height, 128);
    let seed = 123456789;
    for (let row = 0; row < height; row += 1) {
        pixels[row * stride] = 0;
        if (!noise) continue;
        for (let column = 1; column < stride; column += 1) {
            seed ^= seed << 13;
            seed ^= seed >>> 17;
            seed ^= seed << 5;
            pixels[row * stride + column] = seed & 0xff;
        }
    }
    return Buffer.concat([
        Buffer.from('89504e470d0a1a0a', 'hex'),
        chunk('IHDR', header), chunk('IDAT', deflateSync(pixels)), chunk('IEND', Buffer.alloc(0)),
    ]);
}

function webpSize(buffer) {
    assert.equal(detectImageMimeType(buffer), 'image/webp');
    assert.equal(buffer.readUInt32LE(4) + 8, buffer.length);
    const chunk = buffer.toString('ascii', 12, 16);
    if (chunk === 'VP8X') return [buffer.readUIntLE(24, 3) + 1, buffer.readUIntLE(27, 3) + 1];
    assert.equal(chunk, 'VP8 ');
    return [buffer.readUInt16LE(26) & 0x3fff, buffer.readUInt16LE(28) & 0x3fff];
}

test('large webtoon sizing includes both boundaries without affecting ordinary covers or smaller images', () => {
    assert.deepEqual(thumbnailResizeSize({ width: 400, height: 800 }, ONE_MIB), { width: 400, height: 800 });
    assert.deepEqual(thumbnailResizeSize({ width: 400, height: 800 }, ONE_MIB - 1), { width: 500, height: 1000 });
    assert.deepEqual(thumbnailResizeSize({ width: 400, height: 799 }, ONE_MIB), { width: 500, height: 999 });
    assert.deepEqual(thumbnailResizeSize({ width: 800, height: 1600 }, ONE_MIB), { width: 500, height: 1000 });
    assert.deepEqual(thumbnailResizeSize({ width: 800, height: 16000 }, ONE_MIB), { width: 100, height: 2000 });
    assert.deepEqual(thumbnailResizeSize({ width: 800, height: 16000 }, ONE_MIB - 1), { width: 500, height: 10000 });
    assert.deepEqual(thumbnailResizeSize({ width: 1200, height: 1800 }, ONE_MIB * 4), { width: 500, height: 750 });
});

test('very long PNG pages are resized before WebP encoding and leave the source intact', { skip: !cwebpExe }, async () => {
    const source = pngImage(100, 20000, { noise: true });
    const before = Buffer.from(source);
    assert.ok(source.length >= ONE_MIB);
    const result = await encodeLibraryThumbnail(source, { imageName: 'page.png', cwebpExe });
    assert.equal(result.extension, '.webp');
    assert.deepEqual(webpSize(result.buffer), [10, 2000]);
    assert.ok(result.buffer.length < ONE_MIB);
    assert.deepEqual(source, before);
});

test('ordinary covers and small tall PNGs retain the existing 500px width behavior', { skip: !cwebpExe }, async () => {
    for (const [width, height, noise, expected] of [[600, 900, true, [500, 750]], [100, 1000, false, [500, 5000]]]) {
        const source = pngImage(width, height, { noise });
        assert.equal(source.length >= ONE_MIB, noise);
        const result = await encodeLibraryThumbnail(source, { imageName: 'cover.png', cwebpExe });
        assert.deepEqual(webpSize(result.buffer), expected);
    }
});

test('large JPEG webtoon pages use their dimensions before encoding', { skip: !cwebpExe || !ffmpegExe }, async () => {
    const jpeg = spawnSync(ffmpegExe, [
        '-hide_banner', '-loglevel', 'error', '-f', 'image2pipe', '-i', 'pipe:0',
        '-frames:v', '1', '-c:v', 'mjpeg', '-q:v', '2', '-f', 'image2pipe', 'pipe:1',
    ], { input: pngImage(400, 6000, { noise: true }), maxBuffer: 20 * ONE_MIB });
    assert.equal(jpeg.status, 0, jpeg.stderr?.toString());
    assert.ok(jpeg.stdout.length >= ONE_MIB);
    const result = await encodeLibraryThumbnail(jpeg.stdout, { imageName: 'page.jpg', cwebpExe });
    assert.deepEqual(webpSize(result.buffer), [133, 2000]);
    assert.ok(result.buffer.length < ONE_MIB);
});

test('large lossless and transparent WebP pages are resized with transparency preserved', { skip: !cwebpExe }, async t => {
    const directory = await fs.mkdtemp(path.join(os.tmpdir(), 'bookmanager-thumbnail-test-'));
    t.after(() => fs.rm(directory, { recursive: true, force: true }));
    for (const alpha of [false, true]) {
        const inputPath = path.join(directory, 'input.png');
        const outputPath = path.join(directory, 'input.webp');
        await fs.writeFile(inputPath, pngImage(300, 3000, { noise: true, alpha }));
        await execFileAsync(cwebpExe, [inputPath, '-lossless', '-quiet', '-o', outputPath]);
        const source = await fs.readFile(outputPath);
        assert.ok(source.length >= ONE_MIB);
        const result = await encodeLibraryThumbnail(source, { imageName: 'page.webp', cwebpExe });
        assert.deepEqual(webpSize(result.buffer), [200, 2000]);
        assert.ok(result.buffer.length < ONE_MIB);
        if (alpha) assert.ok(result.buffer[20] & 0x10);
    }
});

test('a tall thumbnail that grows beyond 1MiB during encoding is reduced again', { skip: !cwebpExe }, async t => {
    const directory = await fs.mkdtemp(path.join(os.tmpdir(), 'bookmanager-thumbnail-output-test-'));
    t.after(() => fs.rm(directory, { recursive: true, force: true }));
    const inputPath = path.join(directory, 'input.png');
    const outputPath = path.join(directory, 'input.webp');
    await fs.writeFile(inputPath, pngImage(100, 3000, { noise: true, alpha: true }));
    await execFileAsync(cwebpExe, [inputPath, '-q', '20', '-quiet', '-o', outputPath]);
    const source = await fs.readFile(outputPath);
    assert.ok(source.length < ONE_MIB);
    await execFileAsync(cwebpExe, [outputPath, '-resize', '500', '0', '-q', '82', '-quiet', '-o', inputPath]);
    assert.ok((await fs.stat(inputPath)).size >= ONE_MIB);
    const result = await encodeLibraryThumbnail(source, { imageName: 'page.webp', cwebpExe });
    const [width, height] = webpSize(result.buffer);
    assert.ok(height <= 2000);
    assert.ok(Math.abs(width / height - 1 / 30) < 0.001);
    assert.ok(result.buffer.length < ONE_MIB);
});

function nativeImageFixture(width, height) {
    const sizes = [];
    const makeImage = (w, h) => ({
        isEmpty: () => false,
        getSize: () => ({ width: w, height: h }),
        resize(size) {
            sizes.push(size);
            return makeImage(size.width, size.height);
        },
        toPNG: () => pngImage(w, h, { noise: true, alpha: true }),
    });
    return { nativeImage: { createFromBuffer: () => makeImage(width, height) }, sizes };
}

test('PNG fallback keeps tall thumbnails small when WebP is unavailable or fails', async () => {
    for (const encoder of [null, path.join(os.tmpdir(), 'bookmanager-missing-thumbnail-encoder')]) {
        const { nativeImage, sizes } = nativeImageFixture(1000, 4000);
        const result = await encodeLibraryThumbnail(Buffer.alloc(ONE_MIB), { imageName: 'page.gif', cwebpExe: encoder, nativeImage });
        assert.equal(result.extension, '.png');
        assert.equal(detectImageMimeType(result.buffer), 'image/png');
        assert.ok(result.buffer.length < ONE_MIB);
        assert.ok(sizes.length > 1);
        for (const size of sizes) {
            assert.ok(size.width <= 500 && size.height <= 2000);
            assert.ok(Math.abs(size.width / size.height - 0.25) < 0.001);
        }
    }
});

test('PNG fallback leaves ordinary covers at their existing dimensions', async () => {
    const { nativeImage, sizes } = nativeImageFixture(600, 900);
    const result = await encodeLibraryThumbnail(Buffer.alloc(ONE_MIB), { nativeImage });
    assert.equal(result.extension, '.png');
    assert.ok(result.buffer.length > ONE_MIB);
    assert.deepEqual(sizes, [{ width: 500, height: 750, quality: 'best' }]);
});

test('undecodable images still return no encoded thumbnail', async () => {
    assert.equal(await encodeLibraryThumbnail(Buffer.from('invalid'), {
        nativeImage: { createFromBuffer: () => ({ isEmpty: () => true }) },
    }), null);
});
