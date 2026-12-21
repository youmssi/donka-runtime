#!/usr/bin/env node
// Checks the links of the repository's Markdown files: every relative link must reach a file, and
// every #fragment into a Markdown file must match one of its headings (GitHub's anchors) or an
// explicit id. `--external` also requests each http(s) link once, for the weekly run; pull requests
// check the relative links only, so an outside site that is down never blocks a change.
//
//   node scripts/check-links.mjs [--external] [files...]
import { execFileSync } from 'node:child_process';
import console from 'node:console';
import { existsSync, readFileSync, statSync } from 'node:fs';
import path from 'node:path';
import process from 'node:process';
import { setTimeout as sleep } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';

/** GitHub's anchor for a heading: lower case, punctuation dropped, spaces to hyphens. */
export function slug(heading) {
  return heading
    .trim()
    .toLowerCase()
    .replace(/<[^>]+>/g, '')
    .replace(/[^\p{L}\p{N}\s_-]/gu, '')
    .replace(/\s/g, '-');
}

/** Removes fenced code blocks. */
function unfenced(text) {
  return text.replace(/^(```|~~~)[^\n]*\n[\s\S]*?^\1[^\n]*$/gm, '');
}

/** Removes fenced and inline code, where brackets are not links. */
function prose(text) {
  return unfenced(text).replace(/`[^`\n]*`/g, '');
}

/** The anchors a Markdown file offers: its headings (numbered when repeated) and explicit ids. */
export function anchors(text) {
  const found = new Set();
  const seen = new Map();
  for (const match of unfenced(text).matchAll(/^#{1,6}\s+(.+?)\s*#*\s*$/gm)) {
    const base = slug(match[1].replace(/\[([^\]]*)\]\([^)]*\)/g, '$1'));
    const count = seen.get(base) ?? 0;
    seen.set(base, count + 1);
    found.add(count === 0 ? base : `${base}-${count}`);
  }
  for (const match of text.matchAll(/<a\s+(?:id|name)="([^"]+)"/g)) found.add(match[1]);
  return found;
}

/** The link targets of a Markdown text: inline links, references and HTML href/src. */
export function targets(text) {
  const body = prose(text);
  const links = [];
  for (const match of body.matchAll(/!?\[(?:[^\][]|\[[^\]]*\])*\]\(\s*<?([^)\s>]+)>?(?:\s+["'(][^)]*)?\)/g))
    links.push(match[1]);
  for (const match of body.matchAll(/^\s{0,3}\[[^\]]+\]:\s*<?(\S+?)>?(?:\s|$)/gm)) links.push(match[1]);
  for (const match of body.matchAll(/\s(?:href|src)="([^"]+)"/g)) links.push(match[1]);
  return links;
}

const EXTERNAL = /^[a-z][a-z0-9+.-]*:/i;

/** Problems with the relative links of `file` (a path from `root`). */
export function checkFile(root, file, read = (p) => readFileSync(p, 'utf8')) {
  const problems = [];
  const text = read(path.join(root, file));
  for (const link of targets(text)) {
    if (EXTERNAL.test(link) || link.startsWith('//')) continue;
    const [rawPath, fragment] = link.split('#', 2);
    const target = decodeURIComponent(rawPath.split('?')[0]);
    const resolved =
      target === '' ? file : target.startsWith('/') ? target.slice(1) : path.join(path.dirname(file), target);
    const full = path.join(root, resolved);
    if (target !== '' && !existsSync(full)) {
      problems.push(`${file}: ${link} does not exist`);
      continue;
    }
    if (fragment && /\.(md|markdown)$/i.test(resolved) && statSync(full).isFile()) {
      if (!anchors(read(full)).has(decodeURIComponent(fragment))) problems.push(`${file}: ${link} has no such heading`);
    }
  }
  return problems;
}

/** Patterns of outside links not to request, one per line in `.github/link-ignore.txt`. */
function ignored(root) {
  const list = path.join(root, '.github', 'link-ignore.txt');
  if (!existsSync(list)) return [];
  return readFileSync(list, 'utf8')
    .split('\n')
    .map((line) => line.trim())
    .filter((line) => line && !line.startsWith('#'))
    .map((line) => new RegExp(line));
}

async function status(url) {
  for (const method of ['HEAD', 'GET']) {
    try {
      const response = await globalThis.fetch(url, {
        method,
        redirect: 'follow',
        signal: globalThis.AbortSignal.timeout(20_000),
      });
      if (response.status < 400 || response.status === 429 || method === 'GET') return response.status;
    } catch {
      if (method === 'GET') return 0;
    }
  }
  return 0;
}

async function checkExternal(files, root) {
  const skip = ignored(root);
  const urls = new Map();
  // Changelogs are generated and keep the history's links as they were.
  for (const file of files.filter((f) => !/(^|\/)CHANGELOG\.md$/i.test(f)))
    for (const link of targets(readFileSync(path.join(root, file), 'utf8')))
      if (
        /^https?:\/\//.test(link) &&
        !/^https?:\/\/(localhost|127\.|0\.0\.0\.0|[a-z0-9.-]*\.(example|invalid|test|local)\b)/i.test(link)
      )
        if (!skip.some((pattern) => pattern.test(link))) urls.set(link.split('#')[0], file);
  const problems = [];
  for (const [url, file] of urls) {
    let answer = await status(url);
    if (answer === 0 || answer >= 500) {
      await sleep(5000);
      answer = await status(url);
    }
    if (answer === 0 || (answer >= 400 && answer !== 429))
      problems.push(`${file}: ${url} answered ${answer || 'nothing'}`);
  }
  return problems;
}

async function main() {
  const args = process.argv.slice(2);
  const external = args.includes('--external');
  const named = args.filter((a) => a !== '--external');
  const root = execFileSync('git', ['rev-parse', '--show-toplevel'], { encoding: 'utf8' }).trim();
  const files = named.length
    ? named.map((f) => path.relative(root, path.resolve(f)))
    : execFileSync('git', ['ls-files', '-z', '--', '*.md', '*.markdown'], { cwd: root, encoding: 'utf8' })
        .split('\0')
        .filter(Boolean);
  const problems = files.flatMap((file) => checkFile(root, file));
  if (external) problems.push(...(await checkExternal(files, root)));
  for (const problem of problems) console.error(problem);
  console.log(`${files.length} files checked, ${problems.length} broken links`);
  if (problems.length) process.exit(1);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) await main();
