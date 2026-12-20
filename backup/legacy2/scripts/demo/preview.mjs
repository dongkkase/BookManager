import { serveDemo } from './server.mjs';

const port = Number(process.env.BOOKMANAGER_DEMO_PORT || 4186);
if (!Number.isInteger(port) || port < 1024 || port > 65535) throw new Error('잘못된 포트');
try {
    const { origin, id } = await serveDemo(process.argv[2], port);
    console.log('BookManager · 로컬 웹 데모', origin + '/', '\n' + id);
} catch (error) {
    const reason = error.code === 'ENOENT' ? '데모 빌드가 없습니다. npm run demo:build를 먼저 실행하세요.' : error.message;
    console.error(error.code === 'EADDRINUSE' ? '포트를 사용 중입니다. BOOKMANAGER_DEMO_PORT로 다른 포트를 지정하세요.' : reason);
    process.exitCode = 1;
}
