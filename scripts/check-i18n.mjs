import fs from 'node:fs';
import path from 'node:path';
import ts from 'typescript';

const ROOT = path.resolve(import.meta.dirname, '..');
const EN_PATH = path.join(ROOT, 'src', 'i18n', 'en.json');
const AR_PATH = path.join(ROOT, 'src', 'i18n', 'ar.json');
const COMPONENTS_DIR = path.join(ROOT, 'src', 'components');
const APP_FILE = path.join(ROOT, 'src', 'App.tsx');

const CHECKED_ATTRS = new Set(['aria-label', 'title', 'placeholder', 'alt', 'label', 'valueText']);

function flattenKeys(obj, prefix = '', out = new Map()) {
  for (const [k, v] of Object.entries(obj)) {
    const full = prefix ? `${prefix}.${k}` : k;
    if (v && typeof v === 'object' && !Array.isArray(v)) {
      flattenKeys(v, full, out);
    } else {
      out.set(full, String(v ?? ''));
    }
  }
  return out;
}

function extractPlaceholders(str) {
  return [...str.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort();
}

function hasVisibleLetters(text) {
  return /[A-Za-z\u0600-\u06FF]/.test(text);
}

function collectTsxFiles(dir) {
  const results = [];
  if (!fs.existsSync(dir)) return results;
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      results.push(...collectTsxFiles(full));
    } else if (entry.name.endsWith('.tsx')) {
      results.push(full);
    }
  }
  return results;
}

const errors = [];

// 1. Key parity & placeholder parity between en.json and ar.json
const enMap = flattenKeys(JSON.parse(fs.readFileSync(EN_PATH, 'utf8')));
const arMap = flattenKeys(JSON.parse(fs.readFileSync(AR_PATH, 'utf8')));

for (const [key, enVal] of enMap.entries()) {
  if (!arMap.has(key)) {
    errors.push(`[i18n] Missing key in ar.json: "${key}"`);
    continue;
  }
  const arVal = arMap.get(key);
  if (!enVal.trim()) errors.push(`[i18n] Empty value in en.json: "${key}"`);
  if (!arVal.trim()) errors.push(`[i18n] Empty value in ar.json: "${key}"`);

  const enPh = extractPlaceholders(enVal);
  const arPh = extractPlaceholders(arVal);
  if (enPh.join(',') !== arPh.join(',')) {
    errors.push(
      `[i18n] Placeholder mismatch for "${key}": en=[${enPh.join(', ')}] vs ar=[${arPh.join(', ')}]`
    );
  }
}

for (const key of arMap.keys()) {
  if (!enMap.has(key)) {
    errors.push(`[i18n] Extra key in ar.json not present in en.json: "${key}"`);
  }
}

// 2. Zero hardcoded UI literals in src/components/*.tsx and src/App.tsx
const tsxFiles = [...collectTsxFiles(COMPONENTS_DIR), APP_FILE];

for (const filePath of tsxFiles) {
  const sourceText = fs.readFileSync(filePath, 'utf8');
  const sourceFile = ts.createSourceFile(
    filePath,
    sourceText,
    ts.ScriptTarget.Latest,
    true,
    ts.ScriptKind.TSX
  );
  const rel = path.relative(ROOT, filePath);

  function visit(node) {
    if (ts.isJsxText(node)) {
      const cleaned = node.getText(sourceFile).replace(/\s+/g, ' ').trim();
      if (cleaned && hasVisibleLetters(cleaned)) {
        const { line, character } = sourceFile.getLineAndCharacterOfPosition(node.getStart());
        errors.push(`[hardcoded JSX text] ${rel}:${line + 1}:${character + 1} -> "${cleaned}"`);
      }
    } else if (ts.isJsxAttribute(node)) {
      const attrName = node.name.getText(sourceFile);
      if (CHECKED_ATTRS.has(attrName) && node.initializer) {
        if (ts.isStringLiteral(node.initializer) && hasVisibleLetters(node.initializer.text)) {
          const { line, character } = sourceFile.getLineAndCharacterOfPosition(node.getStart());
          errors.push(
            `[hardcoded JSX attr ${attrName}] ${rel}:${line + 1}:${character + 1} -> "${node.initializer.text}"`
          );
        } else if (
          ts.isJsxExpression(node.initializer) &&
          node.initializer.expression &&
          ts.isStringLiteral(node.initializer.expression) &&
          hasVisibleLetters(node.initializer.expression.text)
        ) {
          const { line, character } = sourceFile.getLineAndCharacterOfPosition(node.getStart());
          errors.push(
            `[hardcoded JSX expr ${attrName}] ${rel}:${line + 1}:${character + 1} -> "${node.initializer.expression.text}"`
          );
        }
      }
    }
    ts.forEachChild(node, visit);
  }

  visit(sourceFile);
}

if (errors.length > 0) {
  console.error(`i18n verification failed (${errors.length} issue(s)):\n`);
  for (const err of errors) console.error('  ' + err);
  process.exit(1);
}

console.log(
  `i18n check PASSED: ${enMap.size} keys with 100% EN/AR parity, 0 hardcoded UI literals across ${tsxFiles.length} TSX files.`
);
