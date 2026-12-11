import { readFileSync } from 'node:fs';
import { parse } from '@vue/compiler-sfc';
import ts from 'typescript';

// Source-based fixtures must work with both Git's LF and Windows CRLF checkouts.
export function readSource(path) {
  return readFileSync(path, 'utf8').replace(/\r\n?/g, '\n');
}

// Extract one declaration, without depending on the next function/comment or
// accidentally executing unrelated component setup. Keep its real dependencies
// explicit in the fixture that evaluates it.
function sourceFile(source) {
  if (source.includes('<script')) {
    const { descriptor, errors } = parse(source);
    if (errors.length) throw new Error(`Invalid component: ${errors.join(', ')}`);
    source = descriptor.scriptSetup?.content ?? descriptor.script?.content ?? '';
  }
  return ts.createSourceFile('fixture.ts', source, ts.ScriptTarget.Latest, true);
}

export function functionSource(source, name) {
  const file = sourceFile(source);
  const declaration = file.statements.find(node => ts.isFunctionDeclaration(node) && node.name?.text === name);
  if (!declaration) throw new Error(`Function ${name} was not found in the source`);
  return declaration.getText(file).replace(/^export\s+(?:default\s+)?/, '');
}

export function declarationSource(source, name) {
  const file = sourceFile(source);
  for (const statement of file.statements) {
    if (!ts.isVariableStatement(statement)) continue;
    const declaration = statement.declarationList.declarations.find(node => node.name.getText(file) === name);
    if (declaration) {
      const keyword = statement.declarationList.flags & ts.NodeFlags.Const ? 'const'
        : statement.declarationList.flags & ts.NodeFlags.Let ? 'let' : 'var';
      return `${keyword} ${declaration.getText(file)};`;
    }
  }
  throw new Error(`Declaration ${name} was not found in the source`);
}
