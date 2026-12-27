// Build the browser client separately. Vite never loads the archived desktop
// entry, .env files, telemetry configuration, Electron, or a dev server.
import { existsSync, mkdirSync, readFileSync, readdirSync, renameSync, statSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join, relative, resolve, sep } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const root = fileURLToPath(new URL('../',import.meta.url));
const original = join(root,'backup','legacy2');
const dependencies = join(original,'node_modules');
const client = join(root,'web-client');
const dist = join(root,'dist');
const output = join(dist,'bookmanager-web-client.zip');
const cache = join(root,'.cache','web-client');
const stats = join(cache,'input.json');
const resolver = createRequire(join(original,'package.json'));
const source = (...names) => pathToFileURL(join(original,...names)).href;

function fresh() {
    if (!existsSync(output) || !existsSync(stats)) return false;
    const inputs = JSON.parse(readFileSync(stats));
    return Object.keys(inputs).length > 10 && Object.entries(inputs).every(([name,time]) => {
        const file = join(root,name);
        return existsSync(file) && statSync(file).mtimeMs === time;
    });
}

function licenseOf(pkg) {
    const name = readdirSync(pkg).find(n => /^licen[sc]e(?:\.txt|\.md)?$/i.test(n));
    const info = JSON.parse(readFileSync(join(pkg,'package.json')));
    const file = name && join(pkg,name);
    return [info.name + ' ' + info.version,info.license,file && statSync(file).isFile() && readFileSync(file,'utf8')]
        .filter(Boolean).join('\n');
}

export async function buildBrowser({optional=false,force=false}={}) {
    if (!force && fresh()) return;
    if (!existsSync(join(dependencies,'vite','dist','node','index.js'))) {
        if (optional) return;
        throw new Error('웹 클라이언트 빌드에 필요한 기존 frontend 패키지를 찾지 못했습니다.');
    }
    const { build } = await import(source('node_modules','vite','dist','node','index.js'));
    const { default: pdfAssets } = await import(source('vitePdfAssetsPlugin.js'));
    const { WEB_LIBRARY_HTML, WEB_LIBRARY_CSS, WEB_LIBRARY_JS } = await import(source('electron','servers','web','webLibraryPage.js'));
    const Zip = resolver('adm-zip');
    const icon = join(root,'docs','app.ico');
    const inputs = new Set([fileURLToPath(import.meta.url),icon,join(original,'package-lock.json'),
        join(original,'vitePdfAssetsPlugin.js'),join(original,'electron','servers','web','webLibraryPage.js'),
        join(original,'electron','servers','web','webResponseCache.js')]);
    const packages = new Set(['@fortawesome/free-solid-svg-icons','pdfjs-dist']);
    const collect = file => {
        if (!file || !file.startsWith(root)) return;
        const path = file.split('?')[0];
        const key = path.split(sep + 'node_modules' + sep);
        if (key.length === 1 && existsSync(path)) inputs.add(path);
        else if (key.length > 1) {
            const parts = key.at(-1).split(sep);
            packages.add(parts.slice(0,parts[0].startsWith('@') ? 2 : 1).join('/'));
        }
    };
    const result = await build({
        configFile:false,envFile:false,envDir:join(cache,'empty'),envPrefix:'BM_NO_CLIENT_ENV_',publicDir:false,clearScreen:false,
        root:client,cacheDir:join(cache,'vite'),base:'/',logLevel:'error',
        resolve:{alias:{
            'react-dom':join(dependencies,'react-dom'),react:join(dependencies,'react'),
            '@':join(original,'src'),'@components':join(original,'src','components'),
            '@utils':join(original,'src','utils'),'@i18n':join(original,'src','i18n'),'@styles':join(original,'src','styles'),
        }},
        plugins:[pdfAssets(),{name:'client-inputs',generateBundle(){
            this.getWatchFiles().forEach(collect);
            for (const file of this.getModuleIds()) collect(file);
        }}],
        build:{
            write:false,assetsDir:'assets',sourcemap:false,reportCompressedSize:false,cssCodeSplit:true,
            rollupOptions:{onwarn(warning,send) {
                if (warning.code==='MODULE_LEVEL_DIRECTIVE' && warning.message.includes('use client')) return;
                send(warning);
            }},
        },
    });
    const archive = new Zip();
    const add = (name,content) => {
        if (!name || name.includes('..') || name.startsWith('/') || name.includes('\\')) throw new Error('Invalid web asset');
        archive.addFile(name,Buffer.from(content));
    };
    add('favicon.ico',readFileSync(icon));
    add('library.html',WEB_LIBRARY_HTML);
    add('assets/web-library.css',WEB_LIBRARY_CSS);
    add('assets/web-library.js',WEB_LIBRARY_JS);
    for (const entry of result.output) {
        add(entry.fileName,entry.type==='chunk' ? entry.code : entry.source);
    }
    const notices = [...packages].sort().map(name => join(dependencies,name)).filter(path => existsSync(join(path,'package.json')))
        .map(licenseOf);
    notices.unshift(readFileSync(join(root,'assets','BookManager-LICENSE.txt'),'utf8'));
    add('licenses.txt',notices.join('\n\n'));
    const bytes = archive.toBuffer();
    mkdirSync(cache,{recursive:true});
    mkdirSync(dist,{recursive:true});
    const staging = join(dist,'.web-client-' + process.pid + '.tmp');
    writeFileSync(staging,bytes,{flag:'wx'});
    renameSync(staging,output);
    inputs.add(output);
    writeFileSync(stats,JSON.stringify(Object.fromEntries([...inputs].map(p => [relative(root,p),statSync(p).mtimeMs]))));
    console.log('웹 서재 및 브라우저 뷰어 · ' + archive.getEntryCount() + '개 · ' + Math.round(bytes.length / 1024) + ' KiB');
}

if (process.argv[1] && resolve(process.argv[1])===fileURLToPath(import.meta.url)) {
    await buildBrowser({optional:process.argv.includes('--if-available'),force:process.argv.includes('--force')});
}
