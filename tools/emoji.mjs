// ButterSmooth, GPL-3.0-only with additional terms under section 7: see NOTICE.md.
// crates/shell/res/emoji/emoji.zst: which emojis there are, in which order, what they are called and what else finds them, in
// English. Beside it is one file for each other language the program speaks, so that only one of them is ever unpacked.
//   node tools/emoji.mjs <folder>
// The folder holds, as Unicode publishes them: emoji-test.txt (https://unicode.org/Public/emoji/latest/), and from
// https://github.com/unicode-org/cldr/tree/release-48/common the files annotations/<language>.xml as annotations-<language>.xml
// and annotationsDerived/<language>.xml as annotationsDerived-<language>.xml. Only words are taken, never a picture.
//
// A line is: emoji, marks, name, words, with tabs between. A line with `#` begins the next kind. Marks: `t` has skin tones,
// `v` is one of the men and women of the emoji before it and only found by searching, and a number the version of Unicode's
// emojis it came with, where that is newer than 13. A line of another language is name and words, and belongs to the emoji
// at the same place, without counting the lines with `#`.
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { constants, zstdCompressSync } from 'node:zlib';

const OUT = fileURLToPath(new URL('../crates/shell/res/emoji/', import.meta.url));
const dir = process.argv[2], read = f => readFileSync(join(dir, f), 'utf8');
const KINDS = ['Smileys & Emotion', 'People & Body', 'Animals & Nature', 'Food & Drink', 'Travel & Places', 'Activities', 'Objects', 'Symbols', 'Flags'];
// As the program calls them, and as Unicode does.
const OTHERS = { de: 'de', es: 'es', fr: 'fr', it: 'it', pl: 'pl', pt: 'pt', ru: 'ru', 'zh-cn': 'zh' };
const NEWEST = 17, bare = s => s.replaceAll('\uFE0F', '');
const plain = s => s.replaceAll('&amp;', '&').replaceAll('&lt;', '<').replaceAll('&gt;', '>').replaceAll('’', '\'').trim();

const words = Object.fromEntries(['en', ...Object.values(OTHERS)].map(lang => {
  const all = new Map();
  for (const f of ['annotations', 'annotationsDerived']) {
    for (const [, cp, tts, text] of read(`${f}-${lang}.xml`).matchAll(/<annotation cp="([^"]+)"( type="tts")?[^>]*>([^<]*)</g)) {
      const e = all.get(bare(cp)) ?? all.set(bare(cp), { name: '', more: [] }).get(bare(cp));
      if (tts) e.name = plain(text); else e.more = text.split('|').map(plain).filter(w => w !== 'émoticône');
    }
  }
  return [lang, all];
}));

const list = [];
let kind = '';
for (const l of read('emoji-test.txt').split('\n')) {
  kind = l.match(/^# group: (.*)/)?.[1] ?? kind;
  const m = l.match(/^([0-9A-F ]+?)\s*; fully-qualified\s*# \S+ E(\d+\.\d+) (.*)/);
  if (m) list.push({ kind, s: String.fromCodePoint(...m[1].split(' ').map(x => parseInt(x, 16))), version: Number(m[2]), name: m[3] });
}
const known = new Set(list.map(e => e.s)), TONES = /[\u{1F3FB}-\u{1F3FF}]/u;
// The same rule as `Emoji::toned` in crates/core/src/emoji.rs: after the first sign, and after every further person.
const toned = (s, t) => s.split('\u200D').map((p, i) => {
  const [first, ...rest] = [...p];
  return i === 0 || ['👨', '👩', '🧑'].includes(first) ? first + t + rest.filter(c => c !== '\uFE0F').join('') : p;
}).join('\u200D');

const lines = [], others = Object.fromEntries(Object.keys(OTHERS).map(l => [l, []]));
const said = (lang, e) => {
  const w = words[lang].get(bare(e.s)) ?? { name: lang === 'en' ? e.name : '', more: [] };
  const name = new Set(w.name.toLowerCase().split(/[\s:,()]+/));
  return [w.name, w.more.filter(k => k !== w.name && !k.toLowerCase().split(/\s+/).every(x => name.has(x))).join('|')].join('\t');
};
let now = -1, n = 0, before = '';
for (const e of list) {
  // The typeface of Windows has no flags of countries: it would show two letters.
  if (!KINDS.includes(e.kind) || TONES.test(e.s) || e.version > NEWEST || /^flag:/.test(e.name)) continue;
  const at = Math.min(KINDS.indexOf(e.kind), 7);
  if (at !== now) { lines.push('#'); now = at; }
  // 🤷‍♂️ after 🤷, 👩‍🚀 after 🧑‍🚀.
  const whole = e.s.replace(/\u200D[♀♂]\uFE0F?$/u, '').replace(/^[👨👩]\u200D/u, '🧑\u200D');
  const variant = whole !== e.s && [whole, whole + '\uFE0F'].some(w => w === before || known.has(w)) && now === 1;
  if (!variant) before = e.s;
  const marks = (known.has(toned(e.s, '🏽')) ? 't' : '') + (variant ? 'v' : '') + (e.version > 13 ? e.version : '');
  lines.push([e.s, marks, said('en', e)].join('\t'));
  for (const l in OTHERS) others[l].push(said(OTHERS[l], e));
  n++;
}
console.log(`${n} emojis, ${lines.filter(l => l.split('\t')[1]?.includes('v')).length} of them only searched, ${lines.filter(l => l.split('\t')[1]?.includes('t')).length} with skin tones`);
let sum = 0;
for (const [name, all] of Object.entries({ emoji: lines, ...others })) {
  const text = all.join('\n'), out = zstdCompressSync(text, { params: { [constants.ZSTD_c_compressionLevel]: 22, [constants.ZSTD_c_checksumFlag]: 0 } });
  writeFileSync(join(OUT, `${name}.zst`), out);
  if (process.argv.includes('--show')) writeFileSync(join(dir, `${name}.txt`), text);
  console.log(`${name}: ${Buffer.byteLength(text)} bytes, packed ${out.length}, ${all.filter(l => l.startsWith('\t')).length} without a name`);
  sum += out.length;
}
console.log(`all of them ${sum}`);
