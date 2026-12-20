import assert from 'node:assert/strict';
import { parseAst } from 'vite';

// 인접 함수나 공백을 종료 표식으로 쓰지 않고 실제 선언 단위로 실행한다.
export function componentSource(source, name) {
    const ast = parseAst(source, { jsx: true });
    const fn = ast.body.map(node => node.declaration || node)
        .find(node => node.type === 'FunctionDeclaration' && node.id?.name === name);
    assert(fn, name);
    const declarations = new Map();
    for (const node of fn.body.body) {
        if (node.type !== 'VariableDeclaration') continue;
        for (const declaration of node.declarations) {
            if (declaration.id.type === 'Identifier') declarations.set(declaration.id.name, declaration);
        }
    }
    return (...names) => names.map(key => {
        const node = declarations.get(key);
        assert(node, name + '.' + key);
        return 'const ' + source.slice(node.start, node.end) + ';';
    }).join('\n');
}
